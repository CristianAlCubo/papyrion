//! Mandatory Phase 10 integration tests for `papyrion-server` (in-process via
//! `tower::ServiceExt::oneshot`).

use std::sync::Arc;

use axum::body::{to_bytes, Body};
use axum::http::{header, Method, Request, Response, StatusCode};
use axum::Router;
use base64::Engine as _;
use papyrion_server::{build_router, ServerConfig, ServerState};
use serde_json::{json, Value};
use tempfile::TempDir;
use tower::ServiceExt;

struct TestApp {
    _tmp: TempDir,
    #[allow(dead_code)]
    state: Arc<ServerState>,
    app: Router,
}

impl TestApp {
    fn new() -> Self {
        let tmp = tempfile::tempdir().expect("tempdir");
        let config = ServerConfig::for_tests(tmp.path().join("data"));
        let state = ServerState::new(config).expect("server state");
        let app = build_router(Arc::clone(&state));
        Self {
            _tmp: tmp,
            state,
            app,
        }
    }

    async fn request(&self, req: Request<Body>) -> Response<Body> {
        self.app.clone().oneshot(req).await.expect("oneshot")
    }

    async fn json_request(
        &self,
        method: Method,
        uri: &str,
        token: Option<&str>,
        body: Option<Value>,
    ) -> Response<Body> {
        let mut builder = Request::builder().method(method).uri(uri);
        if let Some(token) = token {
            builder = builder.header(header::AUTHORIZATION, format!("Bearer {token}"));
        }
        let body = match body {
            Some(value) => {
                builder = builder.header(header::CONTENT_TYPE, "application/json");
                Body::from(serde_json::to_vec(&value).expect("serialize json"))
            }
            None => Body::empty(),
        };
        self.request(builder.body(body).expect("request")).await
    }

    async fn register_and_login(&self, username: &str, password: &str) -> (String, String) {
        let resp = self
            .json_request(
                Method::POST,
                "/api/v1/auth/register",
                None,
                Some(json!({ "username": username, "password": password })),
            )
            .await;
        if resp.status() != StatusCode::CREATED {
            let status = resp.status();
            let text = response_text(resp).await;
            panic!("register failed for {username}: {status} {text}");
        }
        let resp = self
            .json_request(
                Method::POST,
                "/api/v1/auth/login",
                None,
                Some(json!({ "username": username, "password": password })),
            )
            .await;
        assert_eq!(resp.status(), StatusCode::OK, "login failed");
        let value = response_json(resp).await;
        let token = value["token"].as_str().expect("token").to_string();
        let user_id = value["user"]["id"].as_str().expect("user id").to_string();
        (token, user_id)
    }

    async fn create_project(&self, token: &str, name: &str) -> String {
        let resp = self
            .json_request(
                Method::POST,
                "/api/v1/projects",
                Some(token),
                Some(json!({ "name": name })),
            )
            .await;
        if resp.status() != StatusCode::CREATED {
            let status = resp.status();
            let value = response_text(resp).await;
            panic!("create project failed: {status} {value}");
        }
        let value = response_json(resp).await;
        value["id"].as_str().expect("project id").to_string()
    }

    async fn put_file(
        &self,
        token: &str,
        project_id: &str,
        path: &str,
        body: Vec<u8>,
        if_match: Option<&str>,
    ) -> Response<Body> {
        let mut builder = Request::builder()
            .method(Method::PUT)
            .uri(format!("/api/v1/projects/{project_id}/files/{path}"))
            .header(header::AUTHORIZATION, format!("Bearer {token}"));
        if let Some(tag) = if_match {
            builder = builder.header(header::IF_MATCH, tag);
        }
        self.request(builder.body(Body::from(body)).expect("request"))
            .await
    }

    async fn get_file(
        &self,
        token: &str,
        project_id: &str,
        path: &str,
        range: Option<&str>,
    ) -> Response<Body> {
        let mut builder = Request::builder()
            .method(Method::GET)
            .uri(format!("/api/v1/projects/{project_id}/files/{path}"))
            .header(header::AUTHORIZATION, format!("Bearer {token}"));
        if let Some(range) = range {
            builder = builder.header(header::RANGE, range);
        }
        self.request(builder.body(Body::empty()).expect("request"))
            .await
    }
}

async fn response_bytes(resp: Response<Body>) -> Vec<u8> {
    to_bytes(resp.into_body(), usize::MAX)
        .await
        .expect("response body")
        .to_vec()
}

async fn response_json(resp: Response<Body>) -> Value {
    let bytes = response_bytes(resp).await;
    serde_json::from_slice(&bytes).unwrap_or_else(|err| {
        panic!(
            "response is not JSON ({err}): {}",
            String::from_utf8_lossy(&bytes)
        )
    })
}

async fn response_text(resp: Response<Body>) -> String {
    String::from_utf8_lossy(&response_bytes(resp).await).to_string()
}

#[tokio::test]
async fn auth_flow_register_login_protected_route_and_logout() {
    let t = TestApp::new();

    let health = t
        .json_request(Method::GET, "/api/v1/health", None, None)
        .await;
    assert_eq!(health.status(), StatusCode::OK);
    let health_json = response_json(health).await;
    assert_eq!(health_json["ok"], true);
    assert!(health_json["version"].is_string());

    // Validation error envelope.
    let bad = t
        .json_request(
            Method::POST,
            "/api/v1/auth/register",
            None,
            Some(json!({ "username": "", "password": "x" })),
        )
        .await;
    assert_eq!(bad.status(), StatusCode::BAD_REQUEST);
    let bad_json = response_json(bad).await;
    assert_eq!(bad_json["code"], "VALIDATION_ERROR");
    assert_eq!(bad_json["retryable"], false);
    assert!(bad_json["message"].is_string());

    // Register.
    let reg = t
        .json_request(
            Method::POST,
            "/api/v1/auth/register",
            None,
            Some(json!({ "username": "alice", "password": "correct-horse" })),
        )
        .await;
    assert_eq!(reg.status(), StatusCode::CREATED);
    let reg_json = response_json(reg).await;
    assert_eq!(reg_json["username"], "alice");
    assert!(reg_json["id"].is_string());
    assert!(reg_json["createdAt"].is_string());

    // Duplicate username -> 409.
    let dup = t
        .json_request(
            Method::POST,
            "/api/v1/auth/register",
            None,
            Some(json!({ "username": "alice", "password": "other-password" })),
        )
        .await;
    assert_eq!(dup.status(), StatusCode::CONFLICT);

    // Wrong password -> 401.
    let wrong = t
        .json_request(
            Method::POST,
            "/api/v1/auth/login",
            None,
            Some(json!({ "username": "alice", "password": "wrong" })),
        )
        .await;
    assert_eq!(wrong.status(), StatusCode::UNAUTHORIZED);
    let wrong_json = response_json(wrong).await;
    assert_eq!(wrong_json["code"], "UNAUTHORIZED");

    // Login.
    let login = t
        .json_request(
            Method::POST,
            "/api/v1/auth/login",
            None,
            Some(json!({ "username": "alice", "password": "correct-horse" })),
        )
        .await;
    assert_eq!(login.status(), StatusCode::OK);
    let login_json = response_json(login).await;
    let token = login_json["token"].as_str().expect("token").to_string();
    assert_eq!(token.len(), 64);
    assert_eq!(login_json["user"]["username"], "alice");
    assert!(login_json["expiresAt"].is_string());

    // Protected route works with Bearer token.
    let list = t
        .json_request(Method::GET, "/api/v1/projects", Some(&token), None)
        .await;
    assert_eq!(list.status(), StatusCode::OK);
    assert_eq!(response_json(list).await, json!([]));

    // Missing token -> 401 envelope.
    let missing = t
        .json_request(Method::GET, "/api/v1/projects", None, None)
        .await;
    assert_eq!(missing.status(), StatusCode::UNAUTHORIZED);
    let missing_json = response_json(missing).await;
    assert_eq!(missing_json["code"], "UNAUTHORIZED");
    assert_eq!(missing_json["retryable"], false);

    // Invalid token -> 401.
    let invalid = t
        .json_request(
            Method::GET,
            "/api/v1/projects",
            Some("not-a-real-token"),
            None,
        )
        .await;
    assert_eq!(invalid.status(), StatusCode::UNAUTHORIZED);

    // Logout revokes the token.
    let logout = t
        .json_request(Method::POST, "/api/v1/auth/logout", Some(&token), None)
        .await;
    assert_eq!(logout.status(), StatusCode::NO_CONTENT);
    let after_logout = t
        .json_request(Method::GET, "/api/v1/projects", Some(&token), None)
        .await;
    assert_eq!(after_logout.status(), StatusCode::UNAUTHORIZED);
    let after_json = response_json(after_logout).await;
    assert_eq!(after_json["code"], "UNAUTHORIZED");
}

#[tokio::test]
async fn registration_can_be_disabled_by_config() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let mut config = ServerConfig::for_tests(tmp.path().join("data"));
    config.allow_registration = false;
    let state = ServerState::new(&config).expect("state");
    let app = build_router(state);
    let req = Request::builder()
        .method(Method::POST)
        .uri("/api/v1/auth/register")
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(
            json!({ "username": "bob", "password": "bob-password" }).to_string(),
        ))
        .expect("request");
    let resp = app.oneshot(req).await.expect("oneshot");
    assert_eq!(resp.status(), StatusCode::FORBIDDEN);
    let value = response_json(resp).await;
    assert_eq!(value["code"], "FORBIDDEN");
}

#[tokio::test]
async fn multi_user_isolation_enforced() {
    let t = TestApp::new();
    let (alice_token, _) = t.register_and_login("alice", "alice-pass").await;
    let (bob_token, _) = t.register_and_login("bob", "bob-pass").await;

    let project_id = t.create_project(&alice_token, "Alice Vault").await;
    let put = t
        .put_file(
            &alice_token,
            &project_id,
            "Notes/Secret.md",
            b"# Secret\n".to_vec(),
            None,
        )
        .await;
    assert_eq!(put.status(), StatusCode::OK);

    // Bob's project list excludes Alice's project.
    let bob_list = t
        .json_request(Method::GET, "/api/v1/projects", Some(&bob_token), None)
        .await;
    assert_eq!(bob_list.status(), StatusCode::OK);
    assert_eq!(response_json(bob_list).await, json!([]));

    let forbidden_statuses = [StatusCode::FORBIDDEN, StatusCode::NOT_FOUND];

    let read = t
        .get_file(&bob_token, &project_id, "Notes/Secret.md", None)
        .await;
    assert!(forbidden_statuses.contains(&read.status()));

    let write = t
        .put_file(
            &bob_token,
            &project_id,
            "Notes/Secret.md",
            b"# Hacked\n".to_vec(),
            None,
        )
        .await;
    assert!(forbidden_statuses.contains(&write.status()));

    let delete = t
        .json_request(
            Method::DELETE,
            &format!("/api/v1/projects/{project_id}/files/Notes/Secret.md"),
            Some(&bob_token),
            None,
        )
        .await;
    assert!(forbidden_statuses.contains(&delete.status()));

    let tree = t
        .json_request(
            Method::GET,
            &format!("/api/v1/projects/{project_id}/tree"),
            Some(&bob_token),
            None,
        )
        .await;
    assert!(forbidden_statuses.contains(&tree.status()));

    let manifest = t
        .json_request(
            Method::GET,
            &format!("/api/v1/projects/{project_id}/sync/manifest"),
            Some(&bob_token),
            None,
        )
        .await;
    assert!(forbidden_statuses.contains(&manifest.status()));

    let changes = t
        .json_request(
            Method::GET,
            &format!("/api/v1/projects/{project_id}/sync/changes?sinceRev=0"),
            Some(&bob_token),
            None,
        )
        .await;
    assert!(forbidden_statuses.contains(&changes.status()));

    let search = t
        .json_request(
            Method::GET,
            &format!("/api/v1/projects/{project_id}/search?q=Secret"),
            Some(&bob_token),
            None,
        )
        .await;
    assert!(forbidden_statuses.contains(&search.status()));

    let move_resp = t
        .json_request(
            Method::POST,
            &format!("/api/v1/projects/{project_id}/move"),
            Some(&bob_token),
            Some(json!({ "fromPath": "Notes/Secret.md", "toPath": "Notes/Stolen.md" })),
        )
        .await;
    assert!(forbidden_statuses.contains(&move_resp.status()));

    // Alice's content is untouched.
    let get = t
        .get_file(&alice_token, &project_id, "Notes/Secret.md", None)
        .await;
    assert_eq!(get.status(), StatusCode::OK);
    assert_eq!(response_bytes(get).await, b"# Secret\n");
}

#[tokio::test]
async fn file_crud_optimistic_concurrency_and_move() {
    let t = TestApp::new();
    let (token, _) = t.register_and_login("carol", "carol-pass").await;
    let pid = t.create_project(&token, "Notes Project").await;

    let content1 = b"# Hello\n\nFirst version.\n";
    let sha1 = papyrion_storage::sha256_bytes(content1);

    // PUT creates file at rev 1 with ETag.
    let put = t
        .put_file(&token, &pid, "Notes/Hello.md", content1.to_vec(), None)
        .await;
    assert_eq!(put.status(), StatusCode::OK);
    let etag1 = put
        .headers()
        .get(header::ETAG)
        .expect("ETag header")
        .to_str()
        .expect("ETag str")
        .to_string();
    assert_eq!(etag1, format!("\"{sha1}\""));
    let put_json = response_json(put).await;
    assert_eq!(put_json["path"], "Notes/Hello.md");
    assert_eq!(put_json["rev"], 1);
    assert_eq!(put_json["sha256"], sha1);
    assert_eq!(put_json["sizeBytes"], content1.len() as u64);
    assert!(put_json["modifiedAt"].is_string());

    // GET returns exact bytes and matching ETag.
    let get = t.get_file(&token, &pid, "Notes/Hello.md", None).await;
    assert_eq!(get.status(), StatusCode::OK);
    assert_eq!(
        get.headers()
            .get(header::ETAG)
            .expect("ETag")
            .to_str()
            .expect("ETag str"),
        etag1
    );
    assert_eq!(
        get.headers()
            .get(header::ACCEPT_RANGES)
            .expect("Accept-Ranges")
            .to_str()
            .expect("Accept-Ranges str"),
        "bytes"
    );
    assert_eq!(response_bytes(get).await, content1);

    // Stale If-Match -> 409 CONFLICT with details and disk unchanged.
    let stale_sha = "0".repeat(64);
    let stale = t
        .put_file(
            &token,
            &pid,
            "Notes/Hello.md",
            b"# Stale overwrite\n".to_vec(),
            Some(&format!("\"{stale_sha}\"")),
        )
        .await;
    assert_eq!(stale.status(), StatusCode::CONFLICT);
    let stale_json = response_json(stale).await;
    assert_eq!(stale_json["code"], "CONFLICT");
    assert_eq!(stale_json["retryable"], false);
    assert_eq!(stale_json["details"]["expectedSha256"], stale_sha);
    assert_eq!(stale_json["details"]["actualSha256"], sha1);
    assert_eq!(stale_json["details"]["path"], "Notes/Hello.md");

    let get_after_stale = t.get_file(&token, &pid, "Notes/Hello.md", None).await;
    assert_eq!(get_after_stale.status(), StatusCode::OK);
    assert_eq!(response_bytes(get_after_stale).await, content1);

    // Matching weak If-Match succeeds -> rev 2 with new ETag.
    let content2 = b"# Hello\n\nSecond version.\n";
    let sha2 = papyrion_storage::sha256_bytes(content2);
    let weak_tag = format!("W/\"{sha1}\"");
    let put2 = t
        .put_file(
            &token,
            &pid,
            "Notes/Hello.md",
            content2.to_vec(),
            Some(&weak_tag),
        )
        .await;
    assert_eq!(put2.status(), StatusCode::OK);
    let etag2 = put2
        .headers()
        .get(header::ETAG)
        .expect("ETag")
        .to_str()
        .expect("ETag str")
        .to_string();
    assert_eq!(etag2, format!("\"{sha2}\""));
    let put2_json = response_json(put2).await;
    assert_eq!(put2_json["rev"], 2);
    assert_eq!(put2_json["sha256"], sha2);

    // Stale If-Match DELETE -> 409 and file remains.
    let stale_del = t
        .request(
            Request::builder()
                .method(Method::DELETE)
                .uri(format!("/api/v1/projects/{pid}/files/Notes/Hello.md"))
                .header(header::AUTHORIZATION, format!("Bearer {token}"))
                .header(header::IF_MATCH, format!("\"{sha1}\""))
                .body(Body::empty())
                .expect("request"),
        )
        .await;
    assert_eq!(stale_del.status(), StatusCode::CONFLICT);
    let get_after_del = t.get_file(&token, &pid, "Notes/Hello.md", None).await;
    assert_eq!(get_after_del.status(), StatusCode::OK);
    assert_eq!(response_bytes(get_after_del).await, content2);

    // Move file: content preserved, old path 404, delete + upsert in change_log.
    let old_content = b"move me\n";
    let old_sha = papyrion_storage::sha256_bytes(old_content);
    let put_old = t
        .put_file(&token, &pid, "Notes/Old.md", old_content.to_vec(), None)
        .await;
    assert_eq!(put_old.status(), StatusCode::OK);

    let move_resp = t
        .json_request(
            Method::POST,
            &format!("/api/v1/projects/{pid}/move"),
            Some(&token),
            Some(json!({ "fromPath": "Notes/Old.md", "toPath": "Notes/New.md" })),
        )
        .await;
    assert_eq!(move_resp.status(), StatusCode::OK);
    let move_json = response_json(move_resp).await;
    assert_eq!(move_json["fromPath"], "Notes/Old.md");
    assert_eq!(move_json["toPath"], "Notes/New.md");
    assert_eq!(move_json["movedFiles"][0]["sha256"], old_sha);
    assert_eq!(move_json["movedFiles"][0]["fromPath"], "Notes/Old.md");
    assert_eq!(move_json["movedFiles"][0]["toPath"], "Notes/New.md");

    let old_get = t.get_file(&token, &pid, "Notes/Old.md", None).await;
    assert_eq!(old_get.status(), StatusCode::NOT_FOUND);
    let new_get = t.get_file(&token, &pid, "Notes/New.md", None).await;
    assert_eq!(new_get.status(), StatusCode::OK);
    assert_eq!(response_bytes(new_get).await, old_content);

    let changes_resp = t
        .json_request(
            Method::GET,
            &format!("/api/v1/projects/{pid}/sync/changes?sinceRev=0"),
            Some(&token),
            None,
        )
        .await;
    assert_eq!(changes_resp.status(), StatusCode::OK);
    let changes = response_json(changes_resp).await;
    let entries = changes["changes"].as_array().expect("changes array");
    let delete_entry = entries
        .iter()
        .find(|entry| entry["path"] == "Notes/Old.md" && entry["action"] == "delete")
        .unwrap_or_else(|| panic!("missing delete change for Notes/Old.md in {changes}"));
    let upsert_entry = entries
        .iter()
        .find(|entry| entry["path"] == "Notes/New.md" && entry["action"] == "upsert")
        .unwrap_or_else(|| panic!("missing upsert change for Notes/New.md in {changes}"));
    assert_eq!(delete_entry["sha256"], Value::Null);
    assert_eq!(upsert_entry["sha256"], old_sha);
    assert!(delete_entry["rev"].as_u64().unwrap() < upsert_entry["rev"].as_u64().unwrap());

    // Internal paths: only `.papyrion/config.json` is readable and writable;
    // all other `.papyrion/*` paths are rejected.
    let internal_get = t
        .get_file(&token, &pid, ".papyrion/cache/index.sqlite", None)
        .await;
    assert!(matches!(
        internal_get.status(),
        StatusCode::FORBIDDEN | StatusCode::BAD_REQUEST
    ));
    let config_get = t
        .get_file(&token, &pid, ".papyrion/config.json", None)
        .await;
    assert_eq!(config_get.status(), StatusCode::OK);
    let config_json = response_json(config_get).await;
    assert_eq!(config_json["id"], pid.as_str());
    let config_bytes = serde_json::to_vec_pretty(&config_json).unwrap();
    let config_put = t
        .put_file(&token, &pid, ".papyrion/config.json", config_bytes, None)
        .await;
    assert_eq!(config_put.status(), StatusCode::OK);
    let internal_put = t
        .put_file(
            &token,
            &pid,
            ".papyrion/cache/index.sqlite",
            b"not allowed".to_vec(),
            None,
        )
        .await;
    assert_eq!(internal_put.status(), StatusCode::FORBIDDEN);

    // Path traversal is rejected.
    let traversal = t
        .put_file(
            &token,
            &pid,
            "Notes/%2e%2e%2fescape.md",
            b"nope".to_vec(),
            None,
        )
        .await;
    assert!(
        matches!(
            traversal.status(),
            StatusCode::BAD_REQUEST | StatusCode::FORBIDDEN | StatusCode::NOT_FOUND
        ),
        "unexpected traversal status: {}",
        traversal.status()
    );
}

#[tokio::test]
async fn resumable_chunked_upload_and_range_download() {
    let t = TestApp::new();
    let (token, _) = t.register_and_login("dave", "dave-pass").await;
    let pid = t.create_project(&token, "Media Vault").await;

    let total_len = 3_670_016usize; // 3.5 MiB
    let data: Vec<u8> = (0..total_len)
        .map(|index| ((index * 31 + 7) % 251) as u8)
        .collect();
    let expected_sha = papyrion_storage::sha256_bytes(&data);

    let init = t
        .json_request(
            Method::POST,
            &format!("/api/v1/projects/{pid}/uploads"),
            Some(&token),
            Some(json!({
                "path": "Assets/Videos/clip.bin",
                "totalBytes": total_len,
                "expectedSha256": expected_sha,
            })),
        )
        .await;
    assert_eq!(init.status(), StatusCode::OK);
    let init_json = response_json(init).await;
    let upload_id = init_json["uploadId"]
        .as_str()
        .expect("uploadId")
        .to_string();
    let chunk_size = init_json["chunkSize"].as_u64().expect("chunkSize") as usize;
    assert_eq!(chunk_size, 1_048_576);

    let chunks: Vec<&[u8]> = data.chunks(chunk_size).collect();
    assert_eq!(chunks.len(), 4);

    let mut offset: usize = 0;
    for (index, chunk) in chunks.iter().enumerate() {
        if index == 2 {
            // Pause after chunk 2 and verify resume offset.
            let status_resp = t
                .json_request(
                    Method::GET,
                    &format!("/api/v1/projects/{pid}/uploads/{upload_id}"),
                    Some(&token),
                    None,
                )
                .await;
            assert_eq!(status_resp.status(), StatusCode::OK);
            let status_json = response_json(status_resp).await;
            assert_eq!(status_json["uploadId"], upload_id.as_str());
            assert_eq!(status_json["path"], "Assets/Videos/clip.bin");
            assert_eq!(status_json["totalBytes"], total_len as u64);
            assert_eq!(status_json["receivedBytes"], 2_097_152);
            assert_eq!(status_json["chunkSize"], 1_048_576);
            assert_eq!(status_json["completed"], false);
        }

        let start = offset;
        let end = offset + chunk.len() - 1;
        let req = Request::builder()
            .method(Method::PUT)
            .uri(format!("/api/v1/projects/{pid}/uploads/{upload_id}"))
            .header(header::AUTHORIZATION, format!("Bearer {token}"))
            .header(
                header::CONTENT_RANGE,
                format!("bytes {start}-{end}/{total_len}"),
            )
            .body(Body::from(chunk.to_vec()))
            .expect("request");
        let resp = t.request(req).await;
        let status = resp.status();
        if status != StatusCode::OK {
            let text = response_text(resp).await;
            panic!("chunk {index} failed: {status} {text}");
        }
        let resp_json = response_json(resp).await;
        assert_eq!(resp_json["receivedBytes"], (end + 1) as u64);
        assert_eq!(resp_json["completed"], end + 1 == total_len);
        offset += chunk.len();
    }
    assert_eq!(offset, total_len);

    // Commit verifies SHA-256 and promotes the file.
    let commit = t
        .json_request(
            Method::POST,
            &format!("/api/v1/projects/{pid}/uploads/{upload_id}/commit"),
            Some(&token),
            None,
        )
        .await;
    let commit_status = commit.status();
    if commit_status != StatusCode::OK {
        let text = response_text(commit).await;
        panic!("commit failed: {commit_status} {text}");
    }
    let commit_json = response_json(commit).await;
    assert_eq!(commit_json["path"], "Assets/Videos/clip.bin");
    assert_eq!(commit_json["sha256"], expected_sha);
    assert_eq!(commit_json["sizeBytes"], total_len as u64);
    assert_eq!(commit_json["rev"], 1);

    // Range download: 206 Partial Content with 1024 exact bytes.
    let range_get = t
        .get_file(&token, &pid, "Assets/Videos/clip.bin", Some("bytes=0-1023"))
        .await;
    assert_eq!(range_get.status(), StatusCode::PARTIAL_CONTENT);
    assert_eq!(
        range_get
            .headers()
            .get(header::CONTENT_RANGE)
            .expect("Content-Range")
            .to_str()
            .expect("Content-Range str"),
        format!("bytes 0-1023/{total_len}")
    );
    assert_eq!(
        range_get
            .headers()
            .get(header::CONTENT_LENGTH)
            .expect("Content-Length")
            .to_str()
            .expect("Content-Length str"),
        "1024"
    );
    assert_eq!(
        range_get
            .headers()
            .get(header::ETAG)
            .expect("ETag")
            .to_str()
            .expect("ETag str"),
        format!("\"{expected_sha}\"")
    );
    let range_bytes = response_bytes(range_get).await;
    assert_eq!(range_bytes.len(), 1024);
    assert_eq!(range_bytes.as_slice(), &data[..1024]);

    // Open-ended range from 2 MiB.
    let open_range = t
        .get_file(
            &token,
            &pid,
            "Assets/Videos/clip.bin",
            Some("bytes=2097152-"),
        )
        .await;
    assert_eq!(open_range.status(), StatusCode::PARTIAL_CONTENT);
    assert_eq!(
        open_range
            .headers()
            .get(header::CONTENT_RANGE)
            .expect("Content-Range")
            .to_str()
            .expect("Content-Range str"),
        format!("bytes 2097152-{}/{total_len}", total_len - 1)
    );
    let open_bytes = response_bytes(open_range).await;
    assert_eq!(open_bytes.as_slice(), &data[2097152..]);

    // Invalid range -> 416 with Content-Range: bytes */total.
    let bad_range = t
        .get_file(
            &token,
            &pid,
            "Assets/Videos/clip.bin",
            Some("bytes=999999999-"),
        )
        .await;
    assert_eq!(bad_range.status(), StatusCode::RANGE_NOT_SATISFIABLE);
    assert_eq!(
        bad_range
            .headers()
            .get(header::CONTENT_RANGE)
            .expect("Content-Range")
            .to_str()
            .expect("Content-Range str"),
        format!("bytes */{total_len}")
    );

    // Upload session is cleaned up after commit.
    let after_commit = t
        .json_request(
            Method::GET,
            &format!("/api/v1/projects/{pid}/uploads/{upload_id}"),
            Some(&token),
            None,
        )
        .await;
    assert_eq!(after_commit.status(), StatusCode::NOT_FOUND);

    // Manifest contains the promoted file.
    let manifest = t
        .json_request(
            Method::GET,
            &format!("/api/v1/projects/{pid}/sync/manifest"),
            Some(&token),
            None,
        )
        .await;
    assert_eq!(manifest.status(), StatusCode::OK);
    let manifest_json = response_json(manifest).await;
    assert_eq!(manifest_json["serverRev"], 1);
    assert_eq!(manifest_json["files"][0]["path"], "Assets/Videos/clip.bin");
    assert_eq!(manifest_json["files"][0]["sha256"], expected_sha);
}

#[tokio::test]
async fn manifest_and_incremental_changes() {
    let t = TestApp::new();
    let (token, _) = t.register_and_login("erin", "erin-pass").await;
    let pid = t.create_project(&token, "Sync Project").await;

    let content_a = b"# A\n";
    let content_b = b"# B\n";
    let content_c = b"# C\n";
    let sha_a = papyrion_storage::sha256_bytes(content_a);
    let sha_b = papyrion_storage::sha256_bytes(content_b);
    let sha_c = papyrion_storage::sha256_bytes(content_c);

    let r1 = t
        .put_file(&token, &pid, "Notes/A.md", content_a.to_vec(), None)
        .await;
    assert_eq!(r1.status(), StatusCode::OK);
    assert_eq!(response_json(r1).await["rev"], 1);
    let r2 = t
        .put_file(&token, &pid, "Notes/B.md", content_b.to_vec(), None)
        .await;
    assert_eq!(r2.status(), StatusCode::OK);
    assert_eq!(response_json(r2).await["rev"], 2);

    let manifest = t
        .json_request(
            Method::GET,
            &format!("/api/v1/projects/{pid}/sync/manifest"),
            Some(&token),
            None,
        )
        .await;
    assert_eq!(manifest.status(), StatusCode::OK);
    let manifest_json = response_json(manifest).await;
    assert_eq!(manifest_json["serverRev"], 2);
    let files = manifest_json["files"].as_array().expect("files");
    assert_eq!(files.len(), 2);
    assert_eq!(files[0]["path"], "Notes/A.md");
    assert_eq!(files[0]["sha256"], sha_a);
    assert_eq!(files[0]["sizeBytes"], content_a.len() as u64);
    assert_eq!(files[0]["rev"], 1);
    assert_eq!(files[1]["path"], "Notes/B.md");
    assert_eq!(files[1]["sha256"], sha_b);
    assert_eq!(files[1]["sizeBytes"], content_b.len() as u64);
    assert_eq!(files[1]["rev"], 2);

    // Delete A (rev 3) then write C (rev 4).
    let del = t
        .json_request(
            Method::DELETE,
            &format!("/api/v1/projects/{pid}/files/Notes/A.md"),
            Some(&token),
            None,
        )
        .await;
    assert_eq!(del.status(), StatusCode::OK);
    let del_json = response_json(del).await;
    assert_eq!(del_json["serverRev"], 3);
    assert_eq!(del_json["deletedPaths"], json!(["Notes/A.md"]));

    let r4 = t
        .put_file(&token, &pid, "Notes/C.md", content_c.to_vec(), None)
        .await;
    assert_eq!(r4.status(), StatusCode::OK);
    assert_eq!(response_json(r4).await["rev"], 4);

    // sinceRev=1 returns only subsequent mutations (rev 2, 3, 4).
    let changes = t
        .json_request(
            Method::GET,
            &format!("/api/v1/projects/{pid}/sync/changes?sinceRev=1"),
            Some(&token),
            None,
        )
        .await;
    assert_eq!(changes.status(), StatusCode::OK);
    let changes_json = response_json(changes).await;
    assert_eq!(changes_json["serverRev"], 4);
    let entries = changes_json["changes"].as_array().expect("changes");
    assert_eq!(entries.len(), 3);
    assert_eq!(entries[0]["rev"], 2);
    assert_eq!(entries[0]["path"], "Notes/B.md");
    assert_eq!(entries[0]["action"], "upsert");
    assert_eq!(entries[0]["sha256"], sha_b);
    assert_eq!(entries[0]["sizeBytes"], content_b.len() as u64);
    assert!(entries[0]["updatedAt"].is_string());
    assert_eq!(entries[1]["rev"], 3);
    assert_eq!(entries[1]["path"], "Notes/A.md");
    assert_eq!(entries[1]["action"], "delete");
    assert!(entries[1]["sha256"].is_null());
    assert_eq!(entries[2]["rev"], 4);
    assert_eq!(entries[2]["path"], "Notes/C.md");
    assert_eq!(entries[2]["action"], "upsert");
    assert_eq!(entries[2]["sha256"], sha_c);

    // sinceRev=3 returns only C.
    let later = t
        .json_request(
            Method::GET,
            &format!("/api/v1/projects/{pid}/sync/changes?sinceRev=3"),
            Some(&token),
            None,
        )
        .await;
    assert_eq!(later.status(), StatusCode::OK);
    let later_json = response_json(later).await;
    let later_entries = later_json["changes"].as_array().expect("changes");
    assert_eq!(later_entries.len(), 1);
    assert_eq!(later_entries[0]["path"], "Notes/C.md");
    assert_eq!(later_entries[0]["rev"], 4);

    // Manifest lists only active files (B and C), no tombstones.
    let manifest2 = t
        .json_request(
            Method::GET,
            &format!("/api/v1/projects/{pid}/sync/manifest"),
            Some(&token),
            None,
        )
        .await;
    assert_eq!(manifest2.status(), StatusCode::OK);
    let manifest2_json = response_json(manifest2).await;
    assert_eq!(manifest2_json["serverRev"], 4);
    let files2 = manifest2_json["files"].as_array().expect("files");
    assert_eq!(files2.len(), 2);
    assert_eq!(files2[0]["path"], "Notes/B.md");
    assert_eq!(files2[0]["sha256"], sha_b);
    assert_eq!(files2[1]["path"], "Notes/C.md");
    assert_eq!(files2[1]["sha256"], sha_c);
}

#[tokio::test]
async fn folder_move_and_delete_track_all_files() {
    let t = TestApp::new();
    let (token, _) = t.register_and_login("grace", "grace-pass").await;
    let pid = t.create_project(&token, "Folders Project").await;

    for (path, body) in [
        ("Drafts/One.md", b"one\n".as_slice()),
        ("Drafts/Sub/Two.md", b"two\n".as_slice()),
    ] {
        let resp = t.put_file(&token, &pid, path, body.to_vec(), None).await;
        assert_eq!(resp.status(), StatusCode::OK);
    }

    // Move the entire folder.
    let moved = t
        .json_request(
            Method::POST,
            &format!("/api/v1/projects/{pid}/move"),
            Some(&token),
            Some(json!({ "fromPath": "Drafts", "toPath": "Archive" })),
        )
        .await;
    assert_eq!(moved.status(), StatusCode::OK);
    let moved_json = response_json(moved).await;
    assert_eq!(moved_json["movedFiles"].as_array().expect("moved").len(), 2);
    assert_eq!(
        t.get_file(&token, &pid, "Drafts/One.md", None)
            .await
            .status(),
        StatusCode::NOT_FOUND
    );
    let archived = t.get_file(&token, &pid, "Archive/Sub/Two.md", None).await;
    assert_eq!(archived.status(), StatusCode::OK);
    assert_eq!(response_bytes(archived).await, b"two\n");

    // Delete the folder: every file under it is tombstoned in the manifest.
    let deleted = t
        .json_request(
            Method::DELETE,
            &format!("/api/v1/projects/{pid}/files/Archive"),
            Some(&token),
            None,
        )
        .await;
    assert_eq!(deleted.status(), StatusCode::OK);
    let deleted_json = response_json(deleted).await;
    let deleted_paths = deleted_json["deletedPaths"].as_array().expect("paths");
    assert_eq!(deleted_paths.len(), 2);

    let manifest = t
        .json_request(
            Method::GET,
            &format!("/api/v1/projects/{pid}/sync/manifest"),
            Some(&token),
            None,
        )
        .await;
    let manifest_json = response_json(manifest).await;
    assert!(manifest_json["files"].as_array().expect("files").is_empty());
    assert_eq!(manifest_json["serverRev"], 8);
}

#[tokio::test]
async fn serve_helper_starts_real_http_listener() {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    let tmp = tempfile::tempdir().expect("tempdir");
    let state = ServerState::new(ServerConfig::for_tests(tmp.path().join("data"))).expect("state");
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind ephemeral port");
    let addr = listener.local_addr().expect("local addr");
    let handle = tokio::spawn(papyrion_server::serve(listener, state));

    let mut stream = None;
    for _ in 0..50 {
        match tokio::net::TcpStream::connect(addr).await {
            Ok(conn) => {
                stream = Some(conn);
                break;
            }
            Err(_) => tokio::task::yield_now().await,
        }
    }
    let mut stream = stream.expect("connect to server");
    stream
        .write_all(b"GET /api/v1/health HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n")
        .await
        .expect("write request");
    let mut buf = Vec::new();
    stream.read_to_end(&mut buf).await.expect("read response");
    let text = String::from_utf8_lossy(&buf);
    assert!(text.starts_with("HTTP/1.1 200"), "response: {text}");
    assert!(text.contains("\"ok\":true"), "response: {text}");
    handle.abort();
}

#[tokio::test]
async fn tree_search_and_batch_push_work() {
    let t = TestApp::new();
    let (token, _) = t.register_and_login("frank", "frank-pass").await;
    let pid = t.create_project(&token, "Search Project").await;

    let content =
        b"---\ntitle: Rust Guide\ntags: [rust, sync]\n---\n\nPapyrion searchable lambda phrase.\n";
    let put = t
        .put_file(&token, &pid, "Notes/Rust.md", content.to_vec(), None)
        .await;
    assert_eq!(put.status(), StatusCode::OK);

    // Tree lists the created file.
    let tree = t
        .json_request(
            Method::GET,
            &format!("/api/v1/projects/{pid}/tree"),
            Some(&token),
            None,
        )
        .await;
    assert_eq!(tree.status(), StatusCode::OK);
    let tree_json = response_json(tree).await;
    let notes = tree_json
        .as_array()
        .expect("tree array")
        .iter()
        .find(|node| node["name"] == "Notes")
        .expect("Notes folder");
    let children = notes["children"].as_array().expect("children");
    assert!(children.iter().any(|node| node["path"] == "Notes/Rust.md"));

    // Server-side FTS search.
    let search = t
        .json_request(
            Method::GET,
            &format!("/api/v1/projects/{pid}/search?q=searchable"),
            Some(&token),
            None,
        )
        .await;
    assert_eq!(search.status(), StatusCode::OK);
    let hits = response_json(search).await;
    let hits_arr = hits.as_array().expect("hits");
    assert_eq!(hits_arr.len(), 1);
    assert_eq!(hits_arr[0]["path"], "Notes/Rust.md");
    assert_eq!(hits_arr[0]["projectId"], pid.as_str());

    // Batch push with conflicting expectedBaseSha256 applies nothing.
    let batch_content = b"batch content\n";
    let encoded = base64::engine::general_purpose::STANDARD.encode(batch_content);
    let conflict_batch = json!({
        "changes": [{
            "path": "Notes/Batch.md",
            "action": "upsert",
            "contentBase64": encoded,
            "expectedBaseSha256": "deadbeef"
        }]
    });
    let resp = t
        .json_request(
            Method::POST,
            &format!("/api/v1/projects/{pid}/sync/batch"),
            Some(&token),
            Some(conflict_batch),
        )
        .await;
    assert_eq!(resp.status(), StatusCode::CONFLICT);
    let resp_json = response_json(resp).await;
    assert_eq!(resp_json["code"], "CONFLICT");
    assert!(resp_json["details"]["conflicts"].is_array());
    let missing = t.get_file(&token, &pid, "Notes/Batch.md", None).await;
    assert_eq!(missing.status(), StatusCode::NOT_FOUND);

    // Successful batch create.
    let ok_batch = json!({
        "changes": [
            {
                "path": "Notes/Batch.md",
                "action": "upsert",
                "contentBase64": encoded,
                "expectedBaseSha256": ""
            },
            {
                "path": "Notes/Extra.txt",
                "action": "upsert",
                "contentBase64": base64::engine::general_purpose::STANDARD.encode(b"extra\n")
            }
        ]
    });
    let resp = t
        .json_request(
            Method::POST,
            &format!("/api/v1/projects/{pid}/sync/batch"),
            Some(&token),
            Some(ok_batch),
        )
        .await;
    assert_eq!(resp.status(), StatusCode::OK);
    let batch_json = response_json(resp).await;
    assert_eq!(batch_json["serverRev"], 3);
    assert_eq!(batch_json["applied"].as_array().expect("applied").len(), 2);
    assert!(batch_json["conflicts"]
        .as_array()
        .expect("conflicts")
        .is_empty());

    let batch_get = t.get_file(&token, &pid, "Notes/Batch.md", None).await;
    assert_eq!(batch_get.status(), StatusCode::OK);
    assert_eq!(response_bytes(batch_get).await, batch_content);
}
