# Dot jobs

On Windows, the `dot-jobs` feature can run a local relay for Studio. A
private subscription can receive signed voice events when the user enables
sharing. The separate test queue uses an ID-only webhook and MCP tools to
claim jobs and return replies.

## Windows Studio relay

Install the `teamy-codex` binary built with `--features dot-jobs` beside
`teamy-transcriber`. Select a per-user connection once with the installed CLI.

```powershell
teamy-codex dot-jobs config set
teamy-codex dot-jobs config show
teamy-codex dot-jobs config check
```

`set` retains the current routing UUID or generates one if absent. To select a
different connection, supply `--connection $connectionId` with a canonical UUID.
`show` redacts the ID. `check` validates offline settings and probes pairing
without starting a process. `clear` removes the selection after checking that
no daemon owns the connection. Stop the selected daemon before clearing or
changing tunnel settings. Each lifecycle command accepts `--connection` and
`--config-dir`.

Open Studio and click **Connect to Dot**. The co-installed `teamy-codex`
executable runs `dot-jobs ensure-running` without a console. Startup serializes
behind a per-connection owner lock and waits for a verified Vox response.
Windows verifies the named-pipe server PID and executable on the connected pipe
before trusting the handshake, then unprotects a temporary user-scoped DPAPI
pairing value in memory. No pairing secret goes to disk or stdout.

**Paired locally** confirms the Windows relay. **Dot delivery ready** also
requires the signed voice subscription and a verified destination. Connect
never starts capture, arms sharing, or submits content. **Send messages to Dot**
requires a separate opt-in action. Disconnect drops consent while leaving the
daemon available for reuse. Loss of the relay or routing changes require
reconnecting and granting fresh consent. Private mode disables sharing.

```powershell
teamy-transcriber dot-bridge status
teamy-transcriber dot-bridge connect
teamy-codex dot-jobs relay-status
teamy-codex dot-jobs stop
teamy-transcriber gui --no-capture
```

`teamy-transcriber gui --no-capture` disables all Studio capture for that
launch without altering saved capture preferences.

Tunnel references use the separate `dot-gate1 config` commands below.
`dot-gate1 config check` validates saved metadata offline without resolving
credentials or requesting a Broker lease.

## Private voice push

Configure the Broker field references and select the official `tunnel-client.exe`
as described under Manual synthetic wake. Use one dedicated signed subscription
on your private tunnel and pause any older ID-only listener before switching.
The push server exposes the MCP event lifecycle with no tools, no job list, no
excerpt fetch, and no public listener.

Its event name stays `dot_job.queued` for connector compatibility. Its payload
contains `kind` (`check` or `voice`), `message_id`, `session`, `sequence`
(a positive monotonically increasing integer for voice messages, `0` for checks),
and `text` (up to 2,048 UTF-8 bytes per batch). Once accepted, hosted retention
applies and text cannot be recalled by switching off sharing.

```powershell
teamy-codex dot-jobs stop
teamy-codex dot-jobs config set --wake-client $tunnelClientExe --inline-push
teamy-codex dot-jobs config check
teamy-transcriber dot-bridge connect
```

Once the relay is `DeliveryReady`, you can also push notes or command output directly from PowerShell without Studio:

```powershell
teamy-codex dot-jobs push "Build finished on main"
git status --short | teamy-codex dot-jobs push
```

`dot-jobs push` sends through the authenticated local Windows named-pipe relay (requiring an already-connected `DeliveryReady` route), automatically splits messages longer than 2,048 UTF-8 bytes into sequential batches under one session UUID, and accepts optional `--session`, `--sequence`, `--connection`, and `--config-dir` flags.

After the tunnel is online, subscribe your dedicated private voice listener.
Keep the destination fixed to the intended private Dot chat, treat dictation as
potentially misheard speech, and confirm consequential actions in chat. Wait for
the trigger to activate, then select **Send test wake** or run
`teamy-codex dot-jobs test-wake`. The generated check contains a one-time
marker. In Studio, copy only the code after **Marker** from the newest check
in the intended private Dot chat. Paste or type it into **Receipt marker** and
click **Verify receipt**. **Wake accepted** confirms test submission only.
**Receipt verified** enables the checkbox while keeping sharing off. A new
test replaces the previous marker. The equivalent CLI accepts the marker on
standard input.

```powershell
Read-Host 'Marker received in the private room' | teamy-codex dot-jobs approve-push
teamy-codex dot-jobs relay-status
```

The pending check expires after five minutes. The saved recipient fingerprint
binds the current connection to the challenge-verified callback; a changed
callback requires a fresh receipt. Reconfiguring the tunnel clears the pin. The
signing secret stays in memory, so after a full daemon restart resume the
dedicated subscription while the tunnel is online if it has not renewed.
Reconnect after a Broker lease expires.

**DeliveryReady** allows a separate user action to turn on sharing. The relay
retains bounded in-memory retry/deduplication metadata (up to 4,096 records for
one hour, evicting completed records first) and never offers text lookup. To
turn off the tunnel and remove the pin, stop the relay and run
`teamy-codex dot-jobs config set --disable-wake`.

### Verifying a voice receipt

The ignored Transcriber test `synthetic_popup_to_verified_dot` is a separate
live test that sends generated synthetic dictation to the verified private
recipient without opening the microphone or reading recorded history. Compare
the sentence and generated reference against the private room receipt before
claiming delivery, and inspect the room before repeating an uncertain send.

## Manual synthetic wake

Build or install `teamy-codex` with `--features dot-jobs` (which enables the `dot-gate1` Broker tunnel runner feature in the same binary):

```powershell
cargo install --path . --features dot-jobs --locked --bin teamy-codex --force
```

Configure the 1Password account and distinct field references for your private
Dot wake tunnel using references only:

```powershell
teamy-codex dot-gate1 config set --account $account --runtime-key-ref $runtimeKeyRef --tunnel-id-ref $tunnelIdRef
teamy-codex dot-gate1 config check
teamy-codex dot-jobs config set --wake-client $tunnelClientExe
teamy-codex dot-jobs config show
teamy-codex dot-jobs config check
```

The wake client path is stored per connection. `config check` verifies the
configured client path, helper binary, and Broker reference metadata offline
before probing local pairing. To remove the wake setting, stop the relay and run
`teamy-codex dot-jobs config set --disable-wake`. To remove the separate Broker
settings, run `teamy-codex dot-gate1 config clear`.

Connect starts an isolated loopback HTTPS MCP service and requests memory leases
from Teamy Broker targeting `https://api.openai.com`. Resolved fields are passed
to `tunnel-client.exe` in a scrubbed child environment. Only the temporary
public loopback certificate and health URL file are written per attempt. When a
Broker lease expires, disconnect and reconnect to request a fresh lease.

**Waiting for Dot subscription** means the tunnel is online and waiting for the
hosted listener. Enable or resume the `dot_job.queued` subscription on your
private Dot connector.

**Wake ready** enables **Send test wake** and `teamy-codex dot-jobs test-wake`.
Each action generates one random job ID. In ID-only mode, event data and the
read-only list contain only opaque IDs and never enable transcript sharing.

## Local validation

```powershell
cargo test --locked --offline --features dot-jobs --test dot_jobs --test dot_relay --test dot_gate1_config
cargo test --locked --offline --features dot-jobs --lib dot_jobs::
cargo test --locked --offline --features dot-gate1 --lib dot_gate1
```

The integration tests run against isolated temporary directories and fixture
receivers without touching live user AppData or hosted resources.

## Hosted Gate 1

Use a restricted runtime key for a disposable Gate 1 tunnel stored in a
dedicated 1Password field in the Broker's configured account. The Windows runner
requests a memory lease from Teamy Broker and passes the key only through the
child process environment. The HTTPS gateway validates the test OAuth identity
and permits only the event lifecycle and `list_queued_jobs`. Keep `/jobs`
routes on loopback.

Use a fresh subscription file in a private directory and generate distinct
caller and connector tokens for the isolated run. Give the loopback Rust
service both tokens, the gateway the connector token, and the CLI the caller
token.

Try a loopback HTTPS issuer on the local Windows host first. The tunnel can
route OAuth discovery and token exchange back to the local issuer. The signed-in
browser opens the authorization URL directly, so it must run on the local
Windows host and trust the test certificate. Verify separately that the hosted
connector accepts this local authorization URL before testing events. If a
public authorization URL is required, approve a temporary hosted test issuer
separately while keeping the MCP gateway and queue on the local Windows host.
[Tunnel OAuth behavior](https://github.com/openai/tunnel-client/blob/v0.0.21/docs/architecture.md#oauth-protected-mcp)

Start the Rust service on loopback port 8797 with the private subscription file:

```powershell
cargo run --locked --offline --features dot-jobs -- --log-filter warn dot-jobs serve --listen $loopbackAddress --subscription-file $subscriptionFile
```

Use the prepared Gate 1 gateway at `https://127.0.0.1:8798/mcp` with a
certificate valid for `127.0.0.1` and a matching CA bundle, forwarding to
`http://127.0.0.1:8797/mcp`. For Gate 1 the gateway must reject `/jobs`,
`claim_job`, and `complete_job`.

The tunnel runner lives inside `teamy-codex` behind the Windows `dot-gate1` Cargo feature (included in `dot-jobs`), pinning `teamy-broker-sdk` by Git revision. Save the account and 1Password field references locally without storing secret values:

```powershell
$account = Read-Host '1Password account'
$runtimeKeyRef = Read-Host 'Runtime API key field reference'
$tunnelIdRef = Read-Host 'Tunnel ID field reference'
cargo build --locked --offline --features dot-gate1 --bin teamy-codex --target-dir target
if ($LASTEXITCODE -ne 0) { throw 'Teamy Codex build failed' }
& '.\target\debug\teamy-codex.exe' dot-gate1 config set `
    --account $account --runtime-key-ref $runtimeKeyRef --tunnel-id-ref $tunnelIdRef
if ($LASTEXITCODE -eq 0) {
    & '.\target\debug\teamy-codex.exe' dot-gate1 config show
}
```

The default config file is `%LOCALAPPDATA%\teamy-codex\dot-gate1.json`. Use
`--broker-config <path>` to select another file. If the saved file is malformed,
run a complete `set` command (including `--tunnel-id-ref` or
`--clear-tunnel-id-ref`) to replace it.

If the default file is absent, the runner accepts `DOT_GATE1_BROKER_ACCOUNT`
and `DOT_GATE1_BROKER_SECRET_REF` with an explicit `--tunnel-id`. With both
references configured, Broker resolves the tunnel ID under its own memory lease
and purges that lease before requesting the runtime key.

```powershell
cargo run --locked --offline --features dot-gate1 -- dot-gate1 run `
    --oauth-issuer $issuerOrigin --tunnel-client $tunnelClientExe `
    --tls-ca-bundle $gatewayCaBundle --gateway-port $gatewayPort --health-port $healthPort
```

Approve only the matching Broker request. Once the client starts, check
`http://127.0.0.1:8799/readyz` and `http://127.0.0.1:8799/ui`. The runner
terminates and reaps the client when the Broker lease expires or on Ctrl+C,
then purges the exact lease.

```powershell
$env:TEAMY_DOT_JOBS_URL = 'http://127.0.0.1:8797'
$job = 'Synthetic Gate 1 fixture' |
    cargo run --locked --offline --features dot-jobs -- --log-filter warn --output-format json dot-jobs submit |
    ConvertFrom-Json
$status = cargo run --locked --offline --features dot-jobs -- --log-filter warn --output-format json dot-jobs status $job.id |
    ConvertFrom-Json
```

Compare the hosted Dot reply with `$job.id`, confirm `delivery` is `accepted`
and `phase` is `queued`, then unsubscribe, revoke the test runtime key, and
remove temporary test resources.

See the [Teamy Docs credential boundary](https://teamdman.github.io/teamy-docs/discord-workflows.html)
and [Teamy Broker SDK](https://github.com/TeamDman/teamy-broker#sdk).

## Hosted Gate 2

Gate 2 requires a separate approval after Gate 1 passes and exercises write
tools and result retrieval. Configure a temporary HTTPS MCP gateway that
validates the OAuth identity and forwards `/mcp` to the loopback service with
the separate connector bearer, keeping `/jobs` on loopback. See OpenAI's
[plugin setup](https://developers.openai.com/plugins/deploy/connect-chatgpt)
and [OAuth requirements](https://developers.openai.com/plugins/build/auth).

1. Prepare an empty subscription file in a private directory and set
   `TEAMY_DOT_JOBS_CALLER_TOKEN` and `TEAMY_DOT_JOBS_CONNECTOR_TOKEN` (each 32
   to 512 printable ASCII characters, distinct).
2. Start the loopback service:

   ```powershell
   cargo run --locked --features dot-jobs -- dot-jobs serve --listen $loopbackAddress --subscription-file $subscriptionFile
   ```

3. Subscribe the dedicated test connector to `dot_job.queued` and instruct Dot
   to claim the job ID and reply with the exact nonce from the prompt.
4. Submit one test job from a second shell with `TEAMY_DOT_JOBS_CALLER_TOKEN`:

   ```powershell
   $env:TEAMY_DOT_JOBS_URL = 'http://127.0.0.1:8797'
   $nonce = [guid]::NewGuid().ToString('N')
   $clock = [Diagnostics.Stopwatch]::StartNew()
   $job = "Reply with this exact nonce and nothing else: $nonce" |
       cargo run --locked --features dot-jobs -- --output-format json dot-jobs submit |
       ConvertFrom-Json
   $jobId = $job.id
   cargo run --locked --features dot-jobs -- --output-format json dot-jobs status $jobId
   $result = cargo run --locked --features dot-jobs -- --output-format json dot-jobs result $jobId |
       ConvertFrom-Json
   if ($result.id -cne $jobId -or $result.reply -cne $nonce) { throw 'Dot smoke test mismatch' }
   "Retrieved the exact nonce after $($clock.ElapsedMilliseconds) ms"
   ```

5. Unsubscribe, remove temporary connectors/OAuth grants, stop the service, and
   delete the temporary subscription file.

Jobs and replies stay in memory and are cleared on restart. Subscription state
survives restarts (1 minute to 24 hours). The queue holds up to 32 jobs per
process.

## Rust client

Enable the `dot-jobs` feature and use
`teamy_codex::dot_jobs::DotJobClient::new(base_url, caller_token)` with
`SubmitDotJobRequest`, `DotJobStatusRequest`, and `DotJobResultRequest`.

## Manually provisioned excerpt service

With a loopback listener and separate caller and connector credentials,
`dot-jobs serve --excerpt-vox <local-endpoint>` activates a separate MCP
catalogue exposing only `read_excerpt`. Use a fresh private subscription file
and set `--listen` explicitly when a gateway depends on a specific port
(default `127.0.0.1:8797`, or `127.0.0.1:0` for an OS-chosen port). Excerpts
stay in memory for up to five minutes and expired entries are evicted
automatically.
