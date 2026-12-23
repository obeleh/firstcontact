#!/bin/bash
set -eu
deny() { echo 'Runner restricted to First Contact main-branch builds' >&2; exit 1; }
[[ "${GITHUB_REPOSITORY:-}" == obeleh/firstcontact ]] || deny
[[ "${GITHUB_EVENT_NAME:-}" == workflow_dispatch || ${GITHUB_EVENT_NAME:-} == push ]] || deny
[[ "${GITHUB_REF:-}" == refs/heads/main ]] || deny
case "${GITHUB_WORKFLOW_REF:-}" in
  obeleh/firstcontact/.github/workflows/runner-benchmark.yml@refs/heads/main) [[ "$GITHUB_EVENT_NAME" == workflow_dispatch ]] || deny ;;
  obeleh/firstcontact/.github/workflows/publish.yml@refs/heads/main) [[ "${GITHUB_JOB:-}" == cross ]] || deny ;;
  obeleh/firstcontact/.github/workflows/server.yml@refs/heads/main) [[ "${GITHUB_JOB:-}" == amd ]] || deny ;;
  *) deny ;;
esac
[[ "${GITHUB_ACTOR:-}" == obeleh || "${GITHUB_ACTOR:-}" == SjuulArtreides ]] || deny
