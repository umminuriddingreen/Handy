# Mac validation — 2026-10-12

Installed app: `/Users/ummi/Applications/Handy Local.app`.
Source: `/Users/ummi/handy-local`, branch `mac-local-writing`.
Stack: Tauri 2, Rust, React/TypeScript; pinned Harper 2.12 core.

Verified on Apple M3 Max, macOS 27.0.1:

- Frontend TypeScript/Vite production build passed.
- New workspace ESLint passed.
- Seven local-writing Rust tests passed, including native CFRange round trip.
- Cargo clippy completed; warnings were in existing upstream code.
- Native arm64 app bundled, ad-hoc signed, installed, and running.
- Installed GUI showed Harper spelling and grammar suggestions for the test sentence.
- Clicking `an` applied the grammar correction to the actual writing field.
- Clicking Read aloud launched the owned `/usr/bin/say` process.
- Pause/resume GUI control passed and was restored to enabled.
- Local TTS output was valid 16 kHz mono PCM WAV, 3.7135625 seconds.
- Installed app transcribed that generated WAV using Moonshine Base: `This is a local speech test, I received the package today.` Model load 538 ms; transcription 82 ms. This verifies file inference, not live microphone capture.
- Moonshine Base archive matched upstream SHA-256 `04bf6ab012cfceebd4ac7cf88c1b31d027bbdd3cd704649b692e2e935236b7e8`.
- Source diff whitespace check passed.

Remaining live checks:

- The first external input fixture exposed an incorrect Accessibility range type. Fixed CFRange type to 4 and added a passing native regression test. Replacing the ad-hoc signed app invalidated its macOS Accessibility grant. The final app currently reports permission required, so cross-app automatic corrections, pause hotkey, and undo are not yet verified on this final binary.
- Native fixture is `/tmp/handy-local-input-fixture`; it disables Apple's built-in autocorrection and checks correction, paste, secure field, and Unicode behavior. Leave keyboard idle during its 10-second run. Earlier unsuccessful runs must not be treated as final proof.
- Microphone capture still needs permission/setup through the dictation onboarding.
- The bundle is a local development build; it is not notarized for distribution.

No Windows runtime testing was performed after the Mac-only instruction. Original Handy checkout and existing Windows install were preserved. No source commits or branch pushes were made.

