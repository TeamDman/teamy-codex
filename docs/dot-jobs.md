# Dot jobs

The `dot-jobs` feature provides a dedicated queue for one test connector.
The CLI and Rust client submit jobs and fetch replies. The connector
subscribes to `dot_job.queued` and calls the queue's MCP tools. The webhook
contains the job ID. The prompt travels in the claim response.

## Local validation

```powershell
cargo test --locked --offline --features dot-jobs --test dot_jobs
cargo test --locked --offline --features dot-jobs --lib dot_jobs::
```

The integration test uses a loopback Rust service and a fixture webhook
receiver. It verifies the signature, replays the event, and checks the
caller and connector permissions. It cannot establish hosted Dot
compatibility.

## Hosted smoke test

Before starting, approve a temporary HTTPS MCP gateway scoped to the
test Dot and a separate OAuth 2.1 test identity. The gateway must validate
the OAuth identity and scope before forwarding `/mcp` to the loopback
service. It must strip the incoming authorization header and supply the
separate upstream connector bearer. Keep the caller's `/jobs` endpoints
on loopback. OpenAI documents the
[plugin setup](https://developers.openai.com/plugins/deploy/connect-chatgpt)
and [OAuth requirements](https://developers.openai.com/plugins/build/auth).
The Rust service handles the upstream bearer and MCP Events. The approved
gateway handles OAuth discovery, token validation and public TLS.

1. In a directory private to the service account, prepare an empty
   subscription file. The server saves the callback URL and signing key
   there. Use a fresh random caller credential and a separate random
   connector credential, each 32 to 512 printable ASCII characters.
   Supply them in the server process environment as
   `TEAMY_DOT_JOBS_CALLER_TOKEN` and `TEAMY_DOT_JOBS_CONNECTOR_TOKEN`.
   Keep the file outside Git and keep the credentials out of shell
   history, logs and command arguments.
2. Start the loopback service with the path stored in `$subscriptionFile`.

   ```powershell
   cargo run --locked --features dot-jobs -- dot-jobs serve --subscription-file $subscriptionFile
   ```

3. After approval, connect the dedicated MCP plugin in ChatGPT with the`
   test OAuth identity. In the hosted Dot, subscribe to the test
   connector's `dot_job.queued` event. Instruct Dot to use only this
   connector, claim the event's job ID, and complete it with the exact
   nonce from the prompt as the entire reply. If event data is absent,
   use the connector's `list_queued_jobs` tool and continue only when
   exactly one job is queued. Approve the claim and completion if the
   workspace prompts for write-tool confirmation.
4. In a second shell, give the CLI only its caller credential in
   `TEAMY_DOT_JOBS_CALLER_TOKEN`. Submit once. Confirm that the returned
   status, the status lookup and the result have the same job ID.

   ```powershell
   $env:TEAMY_DOT_JOBS_URL = 'http://127.0.0.1:8797'
   $nonce = [guid]::NewGuid().ToString('N')
   $clock = [Diagnostics.Stopwatch]::StartNew()
   $job = "Reply with this exact nonce and nothing else: $nonce" |
       cargo run --locked --features dot-jobs -- --output-format json dot-jobs submit |
       ConvertFrom-Json
   $jobId = $job.id
   cargo run --locked --features dot-jobs -- --output-format json dot-jobs status $jobId
   ```

   Check status until `phase` is `completed` and `delivery` is
   `accepted`. Review `delivery_elapsed_ms`, `claim_elapsed_ms` and
   `completion_elapsed_ms`. Webhook receipt and tool actions are recorded
   separately, so a claim can appear before the delivery acknowledgement.

   ```powershell
   $result = cargo run --locked --features dot-jobs -- --output-format json dot-jobs result $jobId |
       ConvertFrom-Json
   if ($result.id -cne $jobId -or $result.reply -cne $nonce) { throw 'Dot smoke test mismatch' }
   "Retrieved the exact nonce after $($clock.ElapsedMilliseconds) ms"
   ```

5. Stop the Dot subscription, remove the test connector and its routing,
   revoke the test OAuth credentials, stop the local service, and delete
   the temporary subscription file. Clear both shells' credential
   variables.

Jobs and replies stay in memory and are cleared on restart. Subscription
state survives restarts, with a lifetime between one minute and 24 hours.
The queue holds up to 32 jobs per process and has no replay or automatic
reclaim of claimed jobs. Use a fresh service instance for the smoke test.

## Rust client

Enable the `dot-jobs` feature and use
`teamy_codex::dot_jobs::DotJobClient::new(base_url, caller_token)`.
Execute `SubmitDotJobRequest { prompt }` for a `JobStatus` with the
generated `JobId`. Build the prompt with `JobPrompt::try_from(text)`.
Execute `DotJobStatusRequest { id }` for the current phase and timings,
or `DotJobResultRequest { id }` for the completed `JobResult`. Each
request uses `.execute(&client).await`, the same path the CLI uses.
