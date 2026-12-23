#!/bin/bash
set -eu
deny() { echo 'Runner restricted to First Contact manual main-branch builds' >&2; exit 1; }
[[ "${GITHUB_REPOSITORY:-}" == obeleh/firstcontact ]] || deny
[[ "${GITHUB_EVENT_NAME:-}" == workflow_dispatch ]] || deny
[[ "${GITHUB_REF:-}" == refs/heads/main ]] || deny
case "${GITHUB_WORKFLOW_REF:-}" in
  obeleh/firstcontact/.github/workflows/runner-benchmark.yml@refs/heads/main) ;;
  obeleh/firstcontact/.github/workflows/publish.yml@refs/heads/main) [[ "${GITHUB_JOB:-}" == cross ]] || deny ;;
  *) deny ;;
esac
[[ "${GITHUB_ACTOR:-}" == obeleh || "${GITHUB_ACTOR:-}" == SjuulArtreides ]] || deny
