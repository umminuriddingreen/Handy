# Handy Local for macOS

One Tauri 2 application with a React/TypeScript interface and Rust services:

- Handy's local speech recognition and push-to-talk pipeline.
- Harper 2.12 spelling and grammar suggestions, compiled into the app.
- Offline read aloud using installed macOS voices.
- Conservative automatic spelling correction in supported focused editable fields.

The main window opens the writing workspace. **Set up dictation and speech models**
opens Handy's microphone permissions, model selection, and shortcut settings.
Speech model downloads need a connection; inference and text analysis run locally.
This personal build disables upstream binary updates and remote LLM postprocessing.

## Typing corrections

Enable **Handy Local** in macOS System Settings → Privacy & Security → Accessibility.
Type a misspelling such as `recieved` followed by a space in a supported text field,
then briefly pause. The service checks that the same field, caret, and exact word
still match before replacing anything. It does not render a screen overlay.

Command-Option-P pauses/resumes. The tray also has a pause/resume item.
Command-Option-Backspace restores the most recent correction within 20 seconds,
provided focus, caret, and text have not moved. Ordinary application undo behavior
depends on the target application's Accessibility implementation.

The service skips secure/password fields, selections, long documents, terminals,
VS Code/Cursor, and known password managers. It requires writable Accessibility
text and selection attributes; applications that do not expose these are skipped.
It monitors completed words by polling, so very fast uninterrupted typing may
skip corrections. Grammar suggestions require explicit acceptance in the workspace.

## Development on Apple silicon

```sh
bun install --frozen-lockfile
bun run build
cd src-tauri
PATH=/opt/homebrew/bin:$PATH CMAKE_POLICY_VERSION_MINIMUM=3.5 cargo test --lib local_writing
cd ..
PATH=/opt/homebrew/bin:$PATH CMAKE_POLICY_VERSION_MINIMUM=3.5 bun run tauri build --debug --bundles app
```

The application uses a separate bundle ID, `com.ummi.handy-local`, to preserve
an existing Handy installation's preferences and recordings. The built app is
ad-hoc signed for local use; distribution requires proper signing and notarization.
