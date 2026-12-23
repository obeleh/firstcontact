# One-job Linux Windows builder

From a trusted main checkout, obtain a short-lived repository runner registration token from Settings → Actions → Runners. Store it in a private file outside the repository. Run the following in a terminal with SSH access to kubemaster.com.

    bash scripts/runner/start.sh < /path/to/private-token-file

Keep the session open. After “Listening for Jobs”, remove the token file. From a second terminal choose **one** job.

    gh workflow run runner-benchmark.yml --ref main
    gh workflow run publish.yml --ref main -f cross_windows=true -f windows_only=true
    gh workflow run publish.yml --ref main -f cross_windows=true

The first command measures two Linux-to-Windows release builds without publishing. The second uploads the Windows ZIP as an Actions artifact independently of the Mac queue. The third runs the full release including GitHub-hosted Mac builds and publication. Use the latter only for an intended release. Push builds and dispatches without the switch use native hosted runners. If the builder goes offline, cancel the queued run before dispatching publish.yml without the switch. A failed cross job automatically triggers a native Windows build. An offline runner leaves a queued job until cancellation or queue expiry.

The pod is disposable, has a two-hour deadline and no service account token or host mounts. Only allow the two manual main workflows and trusted operators. Never use this runner for PRs. Keep publication credentials off the builder. The label alone is not an access control. A compromised trusted job could still attack the host. Use a dedicated machine for untrusted workloads.

The launcher deletes the pod on exit. If interrupted, check the pod and remove any stale offline runner in GitHub Settings before retrying. Each run needs a fresh pod. The release workflow uses the GitHub Rust cache. The benchmark measures a local warm rebuild and excludes cache transfer from its warm timing.
