# Auto-update implementation

The Windows app starts an anonymous latest-release check after the CPUI loop begins, then repeats it every six hours on a worker thread. Manual checks are available from the tray menu and open the main window so progress/results are visible. No HTTP dependency or credentials were added: the updater uses the engine's existing rustls HTTP client, with bounded response bodies, a 30-second body deadline, and HTTPS-only GitHub hosts for redirects.

The updater accepts numeric `major.minor.patch` tags with an optional `v` prefix and updates only when the latest version is strictly greater than `CARGO_PKG_VERSION`. It requires `ZaloToast.exe` and `ZaloToast.exe.sha256`, validates the exact SHA-256 sidecar format and digest before writing any executable file, stages the bytes beside `current_exe()`, renames the current executable to `.old`, installs the staged file, and launches it. A failed rename/spawn attempts rollback. The replacement waits for the prior single-instance mutex to be released, and removes the leftover `.old` on the next startup.

Pure release parsing, version comparison, checksum parsing/verification and GitHub asset-host/path validation have Linux unit tests. The Windows GNU target cross-check compiles the Windows-only replacement, tray and app integration, but does not exercise file replacement, mutex timing or the real desktop. Those behaviors remain unverified until the owner runs the app on Windows.

## Release asset alignment (0.1.3)

The release workflow copies the internal Cargo binary to `dist/ZaloToast.exe`, calculates SHA-256 from that exact file, and writes `ZaloToast.exe.sha256` containing the digest and `ZaloToast.exe` basename. The versioned `ZaloToast-v...-windows-x86_64.zip` contains that executable and README; releases attach the ZIP, raw executable, and checksum sidecar. These names match the updater's required assets. Workflow names and paths were checked locally, but PowerShell packaging, actual publication, and Windows runtime installation still require CI/owner verification. No release, tag, or push was performed during this implementation.
