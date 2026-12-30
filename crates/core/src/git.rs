/// Default project `.gitignore` template (`docs/STORAGE_AND_RECOVERY.md §1`).
///
/// Written on project creation only when no `.gitignore` exists yet; never
/// overwrites an existing user `.gitignore`.
pub const DEFAULT_PROJECT_GITIGNORE: &str = "\
# Papyrion internal caches & runtime state (never commit)
.papyrion/cache/
.papyrion/recovery/
.papyrion/versions/
.papyrion/sync/
.papyrion/logs/
*.papyrion.tmp
*.papyrion.partial

# OS artifacts
.DS_Store
Thumbs.db
desktop.ini
*~
";
