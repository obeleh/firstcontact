# One-job Linux Windows builder

From a trusted main checkout, obtain a short-lived repository runner registration token from Settings → Actions → Runners. Store it in a private file outside the repository. Run the following in a terminal with SSH access to kubemaster.com.

    bash scripts/runner/start.sh < /path/to/private-token-file

Keep the session open. After “Listening for Jobs”, remove the token file. From a second terminal choose **one** job.

    gh workflow run runner-benchmark.yml --ref main
    gh workflow run publish.yml --ref main -f self_hosted=true -f windows_only=true
    gh workflow run publish.yml --ref main -f self_hosted=true

The first command measures two Linux-to-Windows release builds without publishing. The second uploads the Windows ZIP as an Actions artifact independently of the Mac queue. The third runs the full release including GitHub-hosted Mac builds and publication. Use the latter only for an intended release. Pushes and manual releases cross-compile by default. Hosted Ubuntu is used unless the selector can see an idle fc-isolated-cross runner with the optional FC_RUNNER_READ_TOKEN repository secret (read access to repository runners), or the operator forces self_hosted on dispatch. Registration is separate. If the forced runner goes offline, cancel the job and retry without that switch. A failed cross job triggers native Windows. Dispatch with cross_windows=false to select native Windows explicitly.

The pod is disposable, has a two-hour deadline and no service account token or host mounts. Only allow the main server and release workflows and manual main benchmark and trusted operators. Never use this runner for PRs. Keep publication credentials off the builder. The label alone is not an access control. A compromised trusted job could still attack the host. Use a dedicated machine for untrusted workloads.

The launcher deletes the pod on exit. If interrupted, check the pod and remove any stale offline runner in GitHub Settings before retrying. Each run needs a fresh pod. Hosted Linux uses GitHub Rust cache. The self-hosted builder mounts the 100 GiB windows-rust-cache-100gi PVC. Before registration it clears only target and registry if usage reaches 90 GiB or filesystem free space drops below 20 GiB. If less than 20 GiB remains, startup stops. Local-path storage does not guarantee a hard quota. The benchmark measures a local warm rebuild and excludes cache transfer from its warm timing.

## Linux server builds

Use `bash scripts/runner/start.sh server` with the registration token on stdin for the fc-isolated-server label. A trusted push can take this runner for Linux x64 tests and packaging. For a manual server build use `gh workflow run server.yml --ref main -f self_hosted=true` only with a ready server runner. ARM64 and Docker publication stay on hosted runners. A failed VPS build retries on hosted Ubuntu.

The launcher allows one pod at a time to protect the game host and cache. Use the default cross role first when both jobs are due. The other job can run on GitHub. Registering a runner does not grant discovery permissions. Without FC_RUNNER_READ_TOKEN the selectors default to GitHub unless the corresponding manual self_hosted flag is set.

Windows and Mac publication jobs validate and append only their own archives to the same per-commit prerelease. A Windows-only dispatch still stops at the Actions artifact.

## Native Mac

The native Mac runner accepts trusted main pushes and manual mac jobs. Its local supervisor updates the FC_MAC_READY_UNTIL repository variable with a short Unix timestamp lease while idle. The routing job checks the actor and expiry. A stale or missing lease selects GitHub-hosted macOS. A failed native push build retries on macos-15. An already assigned job can still queue if the Mac sleeps before pickup. The manual mac_test option deliberately exercises the native machine without publication or fallback.

On the configured laptop the supervisor is ~/.local/state/firstcontact-mac/listen.sh. Start with bash from a trusted terminal when needed. It has no login item. The runner uses a restricted filesystem profile with a separate HOME and local Rust cache. It shares the user account, so only allow trusted workflows and never run pull requests.
