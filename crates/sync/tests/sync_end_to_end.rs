use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use papyrion_core::{RelPath, SnapshotKind, SyncStateStatus};
use papyrion_server::{serve, ServerConfig, ServerState};
use papyrion_storage::LocalStorageBackend;
use papyrion_sync::{SyncConfig, SyncEngine, SyncResolutionStrategy};
use serde_json::Value;
use sha2::{Digest, Sha256};
use tempfile::TempDir;

struct TestServer {
    _data_dir: TempDir,
    url: String,
    token: String,
    project_id: String,
    task: tokio::task::JoinHandle<()>,
    http: reqwest::Client,
}

impl Drop for TestServer {
    fn drop(&mut self) {
        self.task.abort();
    }
}

async fn start_test_server() -> TestServer {
    let data_dir = TempDir::new().unwrap();
    let config = ServerConfig::for_tests(data_dir.path().to_path_buf());
    let state = ServerState::new(&config).expect("create server state");
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind ephemeral port");
    let addr = listener.local_addr().unwrap();
    let task = tokio::spawn(async move {
        let _ = serve(listener, state).await;
    });
    let url = format!("http://{addr}");
    let http = reqwest::Client::new();

    // Wait until the server answers health checks.
    for _ in 0..100 {
        if let Ok(resp) = http.get(format!("{url}/api/v1/health")).send().await {
            if resp.status().is_success() {
                break;
            }
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }

    // Register + login.
    let username = format!("tester-{}", uuid::Uuid::now_v7());
    let reg = http
        .post(format!("{url}/api/v1/auth/register"))
        .json(&serde_json::json!({"username": username, "password": "correct-horse-battery"}))
        .send()
        .await
        .unwrap();
    assert!(
        reg.status().is_success(),
        "register failed: {}",
        reg.text().await.unwrap_or_default()
    );
    let login = http
        .post(format!("{url}/api/v1/auth/login"))
        .json(&serde_json::json!({"username": username, "password": "correct-horse-battery"}))
        .send()
        .await
        .unwrap();
    assert!(login.status().is_success(), "login failed");
    let login_body: Value = login.json().await.unwrap();
    let token = login_body["token"].as_str().unwrap().to_string();

    // Create remote project.
    let create = http
        .post(format!("{url}/api/v1/projects"))
        .bearer_auth(&token)
        .json(&serde_json::json!({"name": "Sync Test Project"}))
        .send()
        .await
        .unwrap();
    assert!(
        create.status().is_success(),
        "create project failed: {}",
        create.text().await.unwrap_or_default()
    );
    let project_body: Value = create.json().await.unwrap();
    let project_id = project_body["id"].as_str().unwrap().to_string();

    TestServer {
        _data_dir: data_dir,
        url,
        token,
        project_id,
        task,
        http,
    }
}

struct ClientWs {
    _tmp: TempDir,
    root: PathBuf,
    engine: SyncEngine,
}

impl ClientWs {
    fn new(server: &TestServer) -> Self {
        let tmp = TempDir::new().unwrap();
        let root = tmp.path().join("working-copy");
        fs::create_dir_all(&root).unwrap();
        let engine = SyncEngine::new(
            &root,
            &server.project_id,
            SyncConfig {
                server_url: server.url.clone(),
                token: server.token.clone(),
                remote_project_id: server.project_id.clone(),
            },
        )
        .unwrap();
        Self {
            _tmp: tmp,
            root,
            engine,
        }
    }

    fn backend(&self) -> LocalStorageBackend {
        LocalStorageBackend::open_project(&self.root).unwrap()
    }
}

fn sha256_hex(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

#[tokio::test]
async fn two_clients_sync_notes_assets_and_converge_after_conflicts() {
    let server = start_test_server().await;
    let ws_a = ClientWs::new(&server);
    let ws_b = ClientWs::new(&server);

    // Initial working copy setup fetches the shared portable project skeleton
    // (config + .gitignore); first sync then pushes it into the manifest.
    ws_a.engine.initialize_working_copy().await.unwrap();
    ws_b.engine.initialize_working_copy().await.unwrap();
    assert!(ws_a.root.join(".papyrion/config.json").is_file());
    assert!(ws_b.root.join(".papyrion/config.json").is_file());
    let init_a = ws_a.engine.sync_once().await.unwrap();
    assert_eq!(init_a.status, SyncStateStatus::Synced);
    let init_b = ws_b.engine.sync_once().await.unwrap();
    assert_eq!(init_b.status, SyncStateStatus::Synced);
    // Both working copies share the exact same portable config id.
    let cfg_a: Value =
        serde_json::from_str(&fs::read_to_string(ws_a.root.join(".papyrion/config.json")).unwrap())
            .unwrap();
    let cfg_b: Value =
        serde_json::from_str(&fs::read_to_string(ws_b.root.join(".papyrion/config.json")).unwrap())
            .unwrap();
    assert_eq!(cfg_a["id"], cfg_b["id"]);
    assert_eq!(cfg_a["id"], server.project_id);

    // Client A creates a note + image, syncs; Client B receives identical content.
    let backend_a = ws_a.backend();
    let hello = RelPath::parse("Notes/Hello.md").unwrap();
    let note_content = "---\ntitle: Hello\nstatus: draft\ntags:\n  - sync\n---\n\nHello from client A. See [[Hello]].\n";
    backend_a
        .write_document(&hello, note_content, None)
        .unwrap();
    let png_bytes = b"\x89PNG\r\n\x1a\nfake-image-bytes-from-a";
    backend_a
        .import_asset_bytes(&hello, "pic.png", png_bytes)
        .unwrap();

    let push_a = ws_a.engine.sync_once().await.unwrap();
    assert_eq!(push_a.status, SyncStateStatus::Synced);
    assert!(
        push_a.pushed >= 2,
        "expected >=2 pushed files, got {push_a:?}"
    );

    let pull_b = ws_b.engine.sync_once().await.unwrap();
    assert_eq!(pull_b.status, SyncStateStatus::Synced);
    assert!(pull_b.pulled >= 2);

    let backend_b = ws_b.backend();
    assert_eq!(
        backend_b.read_document(&hello).unwrap().raw_content,
        note_content
    );
    assert_eq!(
        backend_b
            .read_binary(&RelPath::parse("Assets/Images/pic.png").unwrap())
            .unwrap(),
        png_bytes
    );
    // Pulled note is indexed on B automatically.
    let hits = backend_b
        .search(&papyrion_core::SearchQuery {
            text: "client A".to_string(),
            filter: None,
            limit: None,
        })
        .unwrap();
    assert!(!hits.is_empty());

    // ------------------------------------------------------------------
    // Conflict: both_modified + keep_both
    // ------------------------------------------------------------------
    backend_a
        .write_document(&hello, "A offline edit", None)
        .unwrap();
    let push_a2 = ws_a.engine.sync_once().await.unwrap();
    assert_eq!(push_a2.pushed, 1);

    let backend_b = ws_b.backend();
    backend_b
        .write_document(&hello, "B offline edit", None)
        .unwrap();
    let conflict_b = ws_b.engine.sync_once().await.unwrap();
    assert_eq!(conflict_b.status, SyncStateStatus::Conflicts);
    assert!(conflict_b.conflicts >= 1);
    // Local file untouched by conflict detection.
    assert_eq!(
        ws_b.backend().read_document(&hello).unwrap().raw_content,
        "B offline edit"
    );
    let status_b = ws_b.engine.load_status().unwrap();
    assert_eq!(status_b.status, SyncStateStatus::Conflicts);
    assert_eq!(status_b.conflict_count, 1);
    let conflict = status_b.conflicts[0].clone();
    assert_eq!(conflict.path, "Notes/Hello.md");
    assert_eq!(conflict.remote_content.as_deref(), Some("A offline edit"));

    ws_b.engine
        .resolve_conflict(&conflict.id, SyncResolutionStrategy::KeepBoth, None)
        .await
        .unwrap();
    assert!(ws_b.engine.load_status().unwrap().conflicts.is_empty());

    // B keeps local original + conflict copy containing remote content.
    assert_eq!(
        ws_b.backend().read_document(&hello).unwrap().raw_content,
        "B offline edit"
    );
    let copy_name = fs::read_dir(ws_b.root.join("Notes"))
        .unwrap()
        .flatten()
        .filter_map(|e| e.file_name().into_string().ok())
        .find(|n| n.starts_with("Hello.conflict-") && n.ends_with(".md"))
        .expect("conflict copy must exist on B");
    assert_eq!(
        fs::read_to_string(ws_b.root.join("Notes").join(&copy_name)).unwrap(),
        "A offline edit"
    );

    // A syncs again and converges to both files (original = B edit, copy = A edit).
    let a_converge = ws_a.engine.sync_once().await.unwrap();
    assert_eq!(a_converge.status, SyncStateStatus::Synced);
    assert_eq!(
        ws_a.backend().read_document(&hello).unwrap().raw_content,
        "B offline edit"
    );
    let copy_rel = RelPath::parse(&format!("Notes/{copy_name}")).unwrap();
    assert_eq!(
        ws_a.backend().read_document(&copy_rel).unwrap().raw_content,
        "A offline edit"
    );

    // ------------------------------------------------------------------
    // Conflict: keep_remote (creates PreRestore snapshot)
    // ------------------------------------------------------------------
    let second = RelPath::parse("Notes/Second.md").unwrap();
    ws_a.backend()
        .write_document(&second, "Second base", None)
        .unwrap();
    ws_a.engine.sync_once().await.unwrap();
    ws_b.engine.sync_once().await.unwrap();
    assert_eq!(
        ws_b.backend().read_document(&second).unwrap().raw_content,
        "Second base"
    );

    ws_a.backend()
        .write_document(&second, "Second A remote edit", None)
        .unwrap();
    ws_a.engine.sync_once().await.unwrap();
    ws_b.backend()
        .write_document(&second, "Second B local edit", None)
        .unwrap();
    let conflict2 = ws_b.engine.sync_once().await.unwrap();
    assert!(conflict2.conflicts >= 1);
    let cid2 = ws_b.engine.load_status().unwrap().conflicts[0].id.clone();
    ws_b.engine
        .resolve_conflict(&cid2, SyncResolutionStrategy::KeepRemote, None)
        .await
        .unwrap();
    assert_eq!(
        ws_b.backend().read_document(&second).unwrap().raw_content,
        "Second A remote edit"
    );
    let versions_b = ws_b.backend().list_versions(&second).unwrap();
    let pre_restore = versions_b
        .iter()
        .find(|s| s.kind == SnapshotKind::PreRestore)
        .expect("keep_remote must snapshot local edits as PreRestore");
    let (_, snapshot_content) = ws_b
        .backend()
        .read_version_content(&second, &pre_restore.id)
        .unwrap();
    assert_eq!(snapshot_content, "Second B local edit");
    assert!(ws_b.engine.sync_once().await.unwrap().conflicts == 0);
    ws_a.engine.sync_once().await.unwrap();

    // ------------------------------------------------------------------
    // Conflict: keep_local
    // ------------------------------------------------------------------
    let third = RelPath::parse("Notes/Third.md").unwrap();
    ws_a.backend()
        .write_document(&third, "Third base", None)
        .unwrap();
    ws_a.engine.sync_once().await.unwrap();
    ws_b.engine.sync_once().await.unwrap();

    ws_a.backend()
        .write_document(&third, "Third A remote", None)
        .unwrap();
    ws_a.engine.sync_once().await.unwrap();
    ws_b.backend()
        .write_document(&third, "Third B local wins", None)
        .unwrap();
    let conflict3 = ws_b.engine.sync_once().await.unwrap();
    assert!(conflict3.conflicts >= 1);
    let cid3 = ws_b.engine.load_status().unwrap().conflicts[0].id.clone();
    ws_b.engine
        .resolve_conflict(&cid3, SyncResolutionStrategy::KeepLocal, None)
        .await
        .unwrap();
    ws_b.engine.sync_once().await.unwrap();
    ws_a.engine.sync_once().await.unwrap();
    assert_eq!(
        ws_a.backend().read_document(&third).unwrap().raw_content,
        "Third B local wins"
    );
    assert_eq!(
        ws_b.backend().read_document(&third).unwrap().raw_content,
        "Third B local wins"
    );

    // ------------------------------------------------------------------
    // 3 MB binary asset via chunked resumable upload
    // ------------------------------------------------------------------
    let big_size = 3 * 1024 * 1024 + 12_345;
    let mut big_bytes = Vec::with_capacity(big_size);
    let mut counter: u32 = 0;
    while big_bytes.len() < big_size {
        big_bytes.extend_from_slice(&counter.to_le_bytes());
        counter = counter.wrapping_mul(1664525).wrapping_add(1013904223);
    }
    big_bytes.truncate(big_size);
    let video_rel = RelPath::parse("Assets/Videos/demo.mp4").unwrap();
    let video_path = ws_a.root.join(video_rel.as_str());
    fs::create_dir_all(video_path.parent().unwrap()).unwrap();
    fs::write(&video_path, &big_bytes).unwrap();

    let big_push = ws_a.engine.sync_once().await.unwrap();
    assert_eq!(big_push.status, SyncStateStatus::Synced);
    assert!(
        big_push.bytes_transferred >= big_size as u64,
        "bytes transferred {}",
        big_push.bytes_transferred
    );
    // No leftover pending upload bookmarks.
    let pending_dir = ws_a.root.join(".papyrion/sync/pending");
    let pending_json_count = fs::read_dir(&pending_dir)
        .map(|rd| {
            rd.flatten()
                .filter(|e| e.path().extension().and_then(|x| x.to_str()) == Some("json"))
                .count()
        })
        .unwrap_or(0);
    assert_eq!(pending_json_count, 0);

    let big_pull = ws_b.engine.sync_once().await.unwrap();
    assert_eq!(big_pull.status, SyncStateStatus::Synced);
    assert_eq!(
        ws_b.backend().read_binary(&video_rel).unwrap().len(),
        big_size
    );
    assert_eq!(ws_b.backend().read_binary(&video_rel).unwrap(), big_bytes);

    // ------------------------------------------------------------------
    // Interrupted chunked upload resumes from receivedBytes
    // ------------------------------------------------------------------
    let resume_size = 2 * 1024 * 1024 + 512 * 1024 + 777;
    let resume_bytes: Vec<u8> = (0..resume_size)
        .map(|i| ((i * 31 + 7) % 251) as u8)
        .collect();
    let resume_rel = "Assets/Videos/resume.mp4";
    let resume_path = ws_a.root.join(resume_rel);
    fs::write(&resume_path, &resume_bytes).unwrap();
    let resume_sha = sha256_hex(&resume_bytes);

    let init_resp = server
        .http
        .post(format!(
            "{}/api/v1/projects/{}/uploads",
            server.url, server.project_id
        ))
        .bearer_auth(&server.token)
        .json(&serde_json::json!({
            "path": resume_rel,
            "totalBytes": resume_bytes.len(),
            "expectedSha256": resume_sha,
        }))
        .send()
        .await
        .unwrap();
    assert!(init_resp.status().is_success(), "init upload failed");
    let init_body: Value = init_resp.json().await.unwrap();
    let upload_id = init_body["uploadId"].as_str().unwrap().to_string();
    let chunk_size = init_body["chunkSize"].as_u64().unwrap_or(1024 * 1024);
    // Upload the first chunk manually (simulating a network drop after chunk 1).
    let first_chunk = &resume_bytes[..chunk_size as usize];
    let end_inclusive = (chunk_size as usize) - 1;
    let chunk_resp = server
        .http
        .put(format!(
            "{}/api/v1/projects/{}/uploads/{}",
            server.url, server.project_id, upload_id
        ))
        .bearer_auth(&server.token)
        .header(
            "Content-Range",
            format!("bytes 0-{end_inclusive}/{}", resume_bytes.len()),
        )
        .body(first_chunk.to_vec())
        .send()
        .await
        .unwrap();
    assert!(chunk_resp.status().is_success(), "first chunk failed");

    // Write the interrupted upload bookmark as the sync client would.
    let pending_dir_a = ws_a.root.join(".papyrion/sync/pending");
    fs::create_dir_all(&pending_dir_a).unwrap();
    let key = sha256_hex(resume_rel.as_bytes());
    let bookmark = serde_json::json!({
        "uploadId": upload_id,
        "path": resume_rel,
        "totalBytes": resume_bytes.len(),
        "nextOffset": chunk_size,
        "expectedSha256": resume_sha,
        "chunkSize": chunk_size,
    });
    fs::write(
        pending_dir_a.join(format!("{key}.json")),
        serde_json::to_vec_pretty(&bookmark).unwrap(),
    )
    .unwrap();

    // Engine resumes, finishes remaining chunks + commit.
    let resume_sync = ws_a.engine.sync_once().await.unwrap();
    assert_eq!(resume_sync.status, SyncStateStatus::Synced);
    assert!(resume_sync.pushed >= 1);
    assert!(!pending_dir_a.join(format!("{key}.json")).exists());

    ws_b.engine.sync_once().await.unwrap();
    assert_eq!(
        ws_b.backend()
            .read_binary(&RelPath::parse(resume_rel).unwrap())
            .unwrap(),
        resume_bytes
    );

    // Client A's local files were never damaged.
    assert_eq!(fs::read(&resume_path).unwrap(), resume_bytes);
}

#[tokio::test]
async fn offline_sync_does_not_fail_or_modify_local_data() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path().join("offline-project");
    let backend = LocalStorageBackend::create_project(&root, "Offline").unwrap();
    let doc = RelPath::parse("Notes/Offline.md").unwrap();
    backend
        .write_document(&doc, "local edits while offline", None)
        .unwrap();
    drop(backend);

    // Unreachable server port -> client reports Offline without errors.
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    drop(listener);

    let engine = SyncEngine::new(
        &root,
        "offline-project",
        SyncConfig {
            server_url: format!("http://127.0.0.1:{port}"),
            token: "dummy-token".to_string(),
            remote_project_id: "remote-project".to_string(),
        },
    )
    .unwrap();

    let summary = engine.sync_once().await.unwrap();
    assert_eq!(summary.status, SyncStateStatus::Offline);
    assert!(summary.conflicts == 0);
    assert!(summary.message.is_some());
    // Local data untouched and still readable.
    let reopened = LocalStorageBackend::open_project(&root).unwrap();
    assert_eq!(
        reopened.read_document(&doc).unwrap().raw_content,
        "local edits while offline"
    );
    // Status exposes offline state for UI status bar.
    let status = engine.load_status().unwrap();
    assert_eq!(status.status, SyncStateStatus::Offline);
    assert_eq!(status.pending_uploads, 0);

    // Manually saving a note path helper works while offline.
    let check_path = Path::new(&root).join("Notes/Offline.md");
    assert!(check_path.is_file());
}
