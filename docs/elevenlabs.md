# ElevenLabs voice-over

ExoMotion can create online speech with your own ElevenLabs API key, then insert the returned MP3 as a normal editable audio layer. Existing offline editing, imports, and exports work without an ElevenLabs account.

## Configure an account profile

1. Open **Home → Settings → ElevenLabs** (or **Add → Audio → ElevenLabs Voice-over** inside a project).
2. Choose **Add API key** and tap **Paste** (Android foreground system clipboard or desktop native clipboard; Ctrl+V also works on desktop), or type into the masked field. ExoMotion reads the clipboard only on an explicit paste action; no profile name is required. Saved keys are displayed as **API Key 1**, **API Key 2**, etc. Stable underlying IDs, saved keys, and MCP scopes are preserved across updates.
3. Optionally enable **Allow MCP voice requests**. A newly added profile is disabled for MCP unless you explicitly enable it.
4. **Save API key**, then use **Get info** on its card. This calls the official read-only subscription endpoint and shows provider-reported included usage, limit, remaining credits, usage percentage and the next reset when available; permission/network errors remain explicit. It does not generate speech or change the active key. The Voice-over workspace separately loads voice and model lists when needed.
5. Choose another saved profile from the profile selector when needed. Each profile is selected individually. In the full-screen Voice-over workspace you may explicitly select up to four approved paid backup profiles for that session. ExoMotion checks the primary paid workspace’s included balance and can route before a generation only to a distinct verified paid workspace with enough included credits and access to the same voice/model. Free plans, shared workspace keys, per-key limits, unknown identities, overage-enabled profiles, API errors, and completed or ambiguous submissions never trigger automatic routing.
6. **Refresh all account quotas** shows each profile’s usage, total, remaining, exact local reset date and distinct verified workspace totals. Keys for a shared workspace count once; unverified workspace identities are excluded from the aggregate. Consolidated billing may share quota across separate workspaces, so the overview is informational, not a pooled credit balance.
7. Remove a saved profile using the local confirmation control. Removing a local profile does not revoke the key at ElevenLabs.

A restricted key needs permission to read the subscription, voices and models, and to generate text-to-speech. Keys are not required for existing audio editing. There is a bounded maximum of 32 saved profiles; each synthesis request is limited to 2,000 characters.

## Generate from the editor

Open **Add → Audio → ElevenLabs Voice-over**, select a saved profile, and refresh its quota. Choose an accessible voice, supported model, language (**Filipino**, **English**, or automatic), and enter your dialogue. **Generate & add at playhead** explicitly requests the online generation. ExoMotion checks that the chosen profile has sufficient included credits, receives real MP3 audio, validates the codec, saves the original in Media, then inserts it using the ordinary audio-layer path. Extend the timeline only if you select that option; otherwise a longer take remains available in Media for later placement.

The render thread never waits for an API network request. The provider may still consume credits when a network request times out or a generated take cannot be inserted; check quota before retrying. After a successful generation, reuse the saved asset instead of generating the same text again.

## Use with MCP

The HTTP, WS/WSS, and stdio MCP server exposes six tools:

| Tool | Purpose |
|---|---|
| `elevenlabs_profiles_list` | Safe local profile labels, identifiers, selection and MCP opt-in. |
| `elevenlabs_quota_overview` | Per-profile included credits and reset dates, deduplicated totals for verified workspaces. |
| `elevenlabs_quota_get` | Included credit balance and next reset Unix timestamp, read-only. |
| `elevenlabs_voices_list` | Accessible provider voices and language information, paginated. |
| `elevenlabs_models_list` | Supported available speech models and languages. |
| `elevenlabs_tts_generate` | Generate speech and add an editable audio asset at a specific frame of the exact active project. |

The agent must read [the MCP ElevenLabs skill](../mcp/skills/elevenlabs.md), use the specific enabled profile, obtain user authorization, and pass `confirmed:true` with the existing project ID and frame. If the owner has locally enabled **Always allow MCP voice requests** for the selected key, omit `confirmed` for that standing permission. Explicit `confirmed:false` always refuses, and backups still require explicit confirmation. It must never request the API key from the user or transmit it as a tool argument. Optional `backup_profile_ids` must contain up to four separate paid workspace profile IDs explicitly authorized for the request. The returned `profile_id_used` and `backup_used` identify the chosen account. Use response alignment, where supplied, for word-timed captions and approximate mouth cues, not as phoneme data.

## Credential protection and account limits

- **Android**: encrypted at rest using AES-GCM with an Android Keystore key; the vault lives in the app-owned no-backup directory and is shared safely by the editor and its MCP service.
- **Windows**: current-user DPAPI protects the local vault at rest.
- **Unix desktop**: private configuration directory and owner-only file permissions (0700/0600); this fallback is not encrypted at rest. It does not depend on a secret-service daemon.
- The application does not export credentials in project ZIP/XML, settings metadata, or the MCP responses. Credentials are stored separately from user projects. Use a dedicated endpoint-scoped, credit-limited key and keep your device secure.
- The native Rust client uses verified TLS to the fixed official API origin, sensitive headers, no redirects, bounded responses, and timeouts. A cross-process lock permits one synthesis request at a time. No silent retry, free-account cycling, per-key-limit bypass or automatic usage-based billing. Optional explicitly authorized paid-workspace backup preflight is bounded to four profiles; only one generation POST is sent.
- Quota and availability are provider-reported and can change. Free account output is for noncommercial use; public sharing requires the provider's required attribution. See [ElevenLabs pricing](https://elevenlabs.io/pricing) and [API authentication](https://elevenlabs.io/docs/api-reference/authentication).

ExoMotion is not affiliated with ElevenLabs. Only the requested text is sent to the synthesis API. Offline editing remains available without the integration.

Generation refuses accounts unless the subscription response confirms that usage-based overages are disabled or unavailable. Disable usage-based billing in ElevenLabs before generating. External usage may still change included quota between requests.

Desktop deployments may explicitly configure a trusted CA bundle through the standard process environment variable `SSL_CERT_FILE`. Without it the client uses the packaged Mozilla roots. Certificate and hostname verification remain enabled. Android uses packaged roots.


## Portable encrypted key backup

Settings → ElevenLabs → Encrypted key backup offers Export and Import. Choose a backup password of at least 12 bytes; the portable .exovoice file encrypts the saved keys using authenticated ChaCha20-Poly1305 with a random salt and nonce and PBKDF2-HMAC-SHA256 (600,000 iterations). Android uses the document picker; desktop uses the native file dialog. No key or password enters MCP, projects or logs. Import merges new keys, skips existing duplicates and rejects wrong passwords or damaged files without changes. Imported keys default to MCP disabled and Always allow off; the owner can grant them locally. Keep encrypted backups private.
