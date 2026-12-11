#!/usr/bin/env bash
# Which tools need a release?
#
# Prints a Markdown report on stdout and always exits 0: it is a report, not a
# gate. Needs git, jq and cargo (for `cargo metadata` only, nothing is built).
# Run it from anywhere inside the repository, with the tags fetched
# (`git fetch --tags`; a CI checkout needs `fetch-depth: 0`).
#
# What the report is built from, per releasable tool:
#
# * Last release: the highest `<binary>-v*` tag. Tags are ordered by version
#   (`sort -V`) on the part after `-v`. `sort -V` puts `1.0.0-rc.1` after
#   `1.0.0`, which is wrong for releases, so pre-releases are ranked apart: a
#   pre-release is the last release only when no final release exists, or when
#   its version (the part before the `-`) is higher than the highest final's.
#   No tag at all reads "never released" and every commit counts.
#
# * The tool's paths: the directory of its release package, and the directory
#   of every workspace crate it reaches through normal or build dependencies,
#   transitively (dev-dependencies are not shipped, so they do not count). Read
#   from `cargo metadata`, as the `changes` job of ci.yml does, so a crate
#   added to a tool or a new path dependency needs no edit here. Only the
#   table of tools below is written down, and it mirrors the allow-list of the
#   `resolve` job of release.yml.
#
# * Own commits: commits since the tag that touch `tools/<tool>/`, markdown
#   files and `tools/<tool>/docs/` excluded (a README or CHANGELOG edit is not a
#   change to ship).
#   Dependency commits: the same for the directories of the workspace
#   dependencies outside `tools/<tool>/`, which today means `tools/rbx-core/`.
#   Lockfile commits: commits that touch Cargo.lock AND change the version of a
#   package this tool's build actually reaches. A commit that only bumps
#   another tool's own version (every release does) or updates a crate this
#   tool does not link is not counted: counting every Cargo.lock commit would
#   mark every tool as due after any release of any tool.
#
# * Unreleased entries: top-level bullets under `## [Unreleased]` in the tool's
#   CHANGELOG.md (up to the next `## [`). Without any bullet, other non-blank,
#   non-heading lines count one each, so a prose entry is not missed.
#
# * Status: `release due` when Unreleased has entries or dependency or lockfile
#   commits exist; `changelog missing` when own code commits exist but
#   Unreleased is empty; `up to date` otherwise.
#
# Not covered on purpose: the root Cargo.toml (workspace-wide settings) and
# .cargo/. A change there that matters to a tool arrives as a commit in the
# tool's own directory or in Cargo.lock.

set -euo pipefail


# tool directory : release package : binary (= tag prefix). Keep in step with
# the allow-list in .github/workflows/release.yml.
TOOLS=(
  "rbx-deploy:rbx:rbx"
  "rbx-account:rbx-account:rbx-account"
  "rbx-apikey:rbx-apikey:rbx-apikey"
  "rbx-assets:rbx-assets-cli:rbx-assets"
  "rbx-download:rbx-download:rbx-download"
  "rbx-flags:rbx-flags-cli:rbx-flags"
  "rbx-grant:rbx-grant:rbx-grant"
  "rbx-observe:rbx-observe:rbx-observe"
  "rbx-open:rbx-open:rbx-open"
  "rbx-ops:rbx-ops:rbx-ops"
  "rbx-questionnaire:rbx-questionnaire:rbx-questionnaire"
)
MAX_SUBJECTS=10

cd "$(git rev-parse --show-toplevel)"

tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT

if ! cargo metadata --format-version 1 --locked --offline >"$tmp/meta.json" 2>"$tmp/meta.err"; then
  cargo metadata --format-version 1 --locked >"$tmp/meta.json" 2>"$tmp/meta.err" || {
    cat "$tmp/meta.err" >&2
    echo "release-plan: cargo metadata failed" >&2
    exit 0
  }
fi

# The workspace crates and external packages a package builds with: lines
# "D <dir relative to the repository root>" and "E <package name>".
# shellcheck disable=SC2016
reach() {
  jq -r --arg pkg "$1" '
    def norm: gsub("\\\\"; "/");
    (.workspace_root | norm) as $root
    | (.packages | map({key: .id, value: .}) | from_entries) as $pk
    | (.resolve.nodes
       | map({key: .id,
              value: [.deps[] | select(any(.dep_kinds[]; .kind != "dev")) | .pkg]})
       | from_entries) as $edges
    | ([.packages[] | select(.name == $pkg and .source == null) | .id] | first) as $start
    | ({seen: [$start], todo: [$start]}
       | until(.todo | length == 0;
           (.todo | map($edges[.] // []) | add // [] | unique) as $next
           | ($next - .seen) as $new
           | {seen: (.seen + $new), todo: $new})
       | .seen) as $ids
    | $ids[] | $pk[.]
    | if .source == null
      then "D " + (.manifest_path | norm | sub("/Cargo.toml$"; "") | ltrimstr($root + "/"))
      else "E " + .name end
  ' <"$tmp/meta.json" | tr -d '\r'
}

# Highest tag of a binary, "" when none. See the rule on pre-releases above.
last_tag() {
  local binary="$1" tag version finals="" pres="" best_final="" best_pre="" core
  while IFS= read -r tag; do
    [ -n "$tag" ] || continue
    version="${tag#"$binary"-v}"
    [[ "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+(-[0-9A-Za-z.]+)?$ ]] || continue
    if [[ "$version" == *-* ]]; then pres+="$version"$'\n'; else finals+="$version"$'\n'; fi
  done < <(git tag --list "${binary}-v*")
  [ -n "$finals" ] && best_final="$(printf '%s' "$finals" | sort -V | tail -n 1)"
  if [ -n "$pres" ]; then
    best_pre="$(printf '%s' "$pres" | sort -V | tail -n 1)"
    core="${best_pre%%-*}"
    if [ -z "$best_final" ]; then
      best_final="$best_pre"
    elif [ "$core" != "$best_final" ] &&
      [ "$(printf '%s\n%s\n' "$best_final" "$core" | sort -V | tail -n 1)" = "$core" ]; then
      best_final="$best_pre"
    fi
  fi
  [ -n "$best_final" ] && printf '%s-v%s' "$binary" "$best_final"
  return 0
}

# Number of entries under `## [Unreleased]` in a changelog.
unreleased_entries() {
  [ -f "$1" ] || { echo 0; return; }
  tr -d '\r' <"$1" | awk '
    /^## \[Unreleased\]/ { on = 1; next }
    /^## \[/             { on = 0 }
    on && /^[-*] /       { bullets++; next }
    on && NF && !/^#/    { other++ }
    END { print (bullets ? bullets : other + 0) }'
}

# "name version" of every package in a Cargo.lock read on stdin.
lock_packages() {
  tr -d '\r' | awk '
    /^name = /    { n = $3; gsub(/"/, "", n) }
    /^version = / { if (n != "") { v = $3; gsub(/"/, "", v); print n " " v; n = "" } }' | sort -u
}

# Package names whose locked version changed in commit $1, memoised.
lock_changes() {
  local c="$1" f="$tmp/lock-$1"
  if [ ! -f "$f" ]; then
    git show "$c^:Cargo.lock" 2>/dev/null | lock_packages >"$tmp/before" || true
    git show "$c:Cargo.lock" 2>/dev/null | lock_packages >"$tmp/after" || true
    comm -3 "$tmp/before" "$tmp/after" | awk '{ print $1 }' | sort -u >"$f"
  fi
  cat "$f"
}

head_sha="$(git rev-parse --short HEAD)"
head_date="$(git log -1 --format=%cs HEAD)"

rows=()
details=()

for entry in "${TOOLS[@]}"; do
  IFS=: read -r tool package binary <<<"$entry"
  own_dir="tools/$tool"

  tag="$(last_tag "$binary")"
  if [ -n "$tag" ]; then
    range="$tag..HEAD"
    last="${tag#"$binary"-v}"
  else
    range="HEAD"
    last="never released"
  fi

  reach "$package" >"$tmp/reach"
  grep '^D ' "$tmp/reach" | cut -c3- | sort -u >"$tmp/dirs"
  grep '^E ' "$tmp/reach" | cut -c3- | sort -u >"$tmp/externals"
  if [ ! -s "$tmp/dirs" ]; then
    echo "release-plan: no workspace package '$package' for $tool" >&2
    continue
  fi

  # Own commits, then each workspace dependency outside the tool's directory.
  own_specs=(":(exclude)*.md" ":(exclude)$own_dir/docs")
  git log --format='%H' "$range" -- "$own_dir" "${own_specs[@]}" >"$tmp/own"

  : >"$tmp/dep"
  while IFS= read -r dir; do
    case "$dir" in "$own_dir" | "$own_dir"/*) continue ;; esac
    git log --format='%H' "$range" -- "$dir" ":(exclude)*.md" ":(exclude)$dir/docs" >>"$tmp/dep"
  done <"$tmp/dirs"
  awk '!seen[$0]++' "$tmp/dep" >"$tmp/dep.u"

  : >"$tmp/lock"
  while IFS= read -r c; do
    [ -n "$c" ] || continue
    if lock_changes "$c" | grep -Fxqf "$tmp/externals" -; then echo "$c" >>"$tmp/lock"; fi
  done < <(git log --format='%H' "$range" -- Cargo.lock)

  n_own="$(grep -c . "$tmp/own" || true)"
  n_dep="$(grep -c . "$tmp/dep.u" || true)"
  n_lock="$(grep -c . "$tmp/lock" || true)"
  n_unrel="$(unreleased_entries "$own_dir/CHANGELOG.md")"

  if [ "$n_unrel" -gt 0 ] || [ "$n_dep" -gt 0 ] || [ "$n_lock" -gt 0 ]; then
    status="release due"
  elif [ "$n_own" -gt 0 ]; then
    status="changelog missing"
  else
    status="up to date"
  fi

  rows+=("| $tool | $last | $status | $n_own | $n_dep | $n_lock | $n_unrel |")

  if [ "$status" != "up to date" ]; then
    # One line per commit, labelled with every reason it counts.
    {
      sed 's/$/\town/' "$tmp/own"
      sed 's/$/\tdependency/' "$tmp/dep.u"
      sed 's/$/\tlockfile/' "$tmp/lock"
    } | awk -F'\t' '
      { if (!($1 in labels)) order[++n] = $1; labels[$1] = labels[$1] (labels[$1] ? ", " : "") $2 }
      END { for (i = 1; i <= n; i++) print order[i] "\t" labels[order[i]] }' >"$tmp/commits"
    block="### $tool"$'\n\n'
    if [ ! -s "$tmp/commits" ]; then
      block+="No commit since $last: the changelog entries are waiting for a release."$'\n'
    else
      shown=0
      while IFS=$'\t' read -r c why; do
        if [ "$shown" -ge "$MAX_SUBJECTS" ]; then break; fi
        subject="$(git log -1 --format='%h %s' "$c")"
        block+="- \`${subject%% *}\` ${subject#* } (${why})"$'\n'
        shown=$((shown + 1))
      done <"$tmp/commits"
      total="$(grep -c . "$tmp/commits")"
      if [ "$total" -gt "$shown" ]; then block+="- ... and $((total - shown)) more"$'\n'; fi
    fi
    details+=("$block")
  fi
done

# rbx-core is a library: no release of its own, but its Unreleased section is
# what the consumers listed as "release due" will be built on.
core_unrel="$(unreleased_entries tools/rbx-core/CHANGELOG.md)"

echo "# Release plan"
echo
echo "Computed at \`$head_sha\` ($head_date)."
echo
echo "| Tool | Last release | Status | Own commits | Dependency commits | Lockfile commits | Unreleased entries |"
echo "| --- | --- | --- | --- | --- | --- | --- |"
printf '%s\n' "${rows[@]}"
echo
echo "rbx-core is a library and has no release of its own. Its changelog holds $core_unrel unreleased entries."
if [ "${#details[@]}" -gt 0 ]; then
  echo
  echo "## Needing attention"
  for block in "${details[@]}"; do
    echo
    printf '%s' "$block"
  done
fi
exit 0
