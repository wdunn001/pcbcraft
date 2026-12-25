#!/usr/bin/env bash
# Reports the median duration and median queue wait of each CI job over recent
# completed runs, from the GitHub Actions API. Only successful jobs count, so a
# cancelled or failed job does not shorten or stretch a median.
#
# Usage: scripts/ci-job-durations.sh [-w workflow] [-n runs] [-b branch] [-e event]
#   -w  workflow file (default ci.yml)
#   -n  how many runs to read, 1 to 100 (default 20). Costs one API request per run.
#   -b  only runs of this branch
#   -e  only runs of this event, for example push or pull_request
# The repository is GITHUB_REPOSITORY, or wdunn001/pcbcraft. Needs `gh`, signed in.
set -euo pipefail

usage() {
  sed -n '2,/^set /{/^set /d;s/^# \{0,1\}//;p}' "$0" >&2
  exit 2
}

repo="${GITHUB_REPOSITORY:-wdunn001/pcbcraft}"
workflow=ci.yml
runs=20
filter=""
while getopts 'w:n:b:e:h' option; do
  case "$option" in
    w) workflow="$OPTARG" ;;
    n) runs="$OPTARG" ;;
    b) filter="$filter&branch=$OPTARG" ;;
    e) filter="$filter&event=$OPTARG" ;;
    *) usage ;;
  esac
done
if ! [[ "$runs" =~ ^[0-9]+$ ]] || [ "$runs" -lt 1 ] || [ "$runs" -gt 100 ]; then
  usage
fi

ids=$(gh api "repos/$repo/actions/workflows/$workflow/runs?status=completed&per_page=$runs$filter" \
  --jq '.workflow_runs[].id')
if [ -z "$ids" ]; then
  echo "No completed runs found."
  exit 0
fi

# One line per successful job: name, duration and queue wait in seconds.
rows=$(for id in $ids; do
  gh api "repos/$repo/actions/runs/$id/jobs?per_page=100" --jq '
    .jobs[] | select(.conclusion == "success")
    | [.name,
       ((.completed_at | fromdate) - (.started_at | fromdate)),
       ((.started_at | fromdate) - (.created_at | fromdate))]
    | @tsv'
done)
if [ -z "$rows" ]; then
  echo "No successful jobs in those runs."
  exit 0
fi

# median COLUMN: prints "name<TAB>median<TAB>count" per job. Negative values are
# skipped: a re-run copies earlier successful jobs with a creation time after
# their start, so their queue wait is unknown.
median() {
  printf '%s\n' "$rows" | cut -f "1,$1" | awk -F '\t' '$2 >= 0' |
    LC_ALL=C sort -t "$(printf '\t')" -k1,1 -k2,2n | awk -F '\t' '
    function flush() {
      if (n) printf "%s\t%d\t%d\n", name, int((v[int((n + 1) / 2)] + v[int(n / 2) + 1]) / 2), n
    }
    $1 != name { flush(); name = $1; n = 0 }
    { v[++n] = $2 }
    END { flush() }'
}

echo "$workflow: successful jobs in the last $(printf '%s\n' "$ids" | wc -l) completed runs of $repo"
printf '%-36s %5s %10s %10s\n' Job Count Duration Queued
# Longest job first; "-" when no queue wait is known.
awk -F '\t' -v OFS='\t' '
  NR == FNR { wait[$1] = $2; next }
  { print $1, $3, $2, ($1 in wait ? wait[$1] : "") }
' <(median 3) <(median 2) | LC_ALL=C sort -t "$(printf '\t')" -k3,3nr | awk -F '\t' '
  function clock(s) { return s == "" ? "-" : sprintf("%dm %02ds", s / 60, s % 60) }
  { printf "%-36s %5d %10s %10s\n", $1, $2, clock($3), clock($4) }'
