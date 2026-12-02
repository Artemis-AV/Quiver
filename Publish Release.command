#!/bin/zsh
# Publish Release: double-click in Finder to publish what's on main as a new
# version of Overlay Studio. GitHub builds it on a Mac, runs every test, and
# only then publishes the release; installed copies update themselves after
# that.
#
# The first run asks for a GitHub token (README: "Publishing a release") and
# keeps it in your Keychain as "Overlay Studio releases". Nothing needs
# installing: this uses curl and the JavaScript that comes with macOS.

emulate -L zsh
autoload -Uz is-at-least
clear 2>/dev/null

API=${OS_PUBLISH_API:-https://api.github.com}
API=${API%/}
REPO=${OS_PUBLISH_REPO:-Artemis-AV/overlay-studio}
WORKFLOW=release.yml
KEYCHAIN="Overlay Studio releases"
OLD_KEYCHAIN="Overlay Relay releases"
POLL=${OS_PUBLISH_POLL:-10}
TOKEN_HELP="Make one at github.com/settings/personal-access-tokens/new:
  - Name: Overlay Studio releases
  - Repository access: Only select repositories, then overlay-studio
  - Repository permissions: Actions: Read and write, and Contents: Read-only"

finish() {
  echo
  if [[ -z "$OS_PUBLISH_YES" ]]; then
    printf 'Press Return to close this window. '
    read -r _
  fi
  exit $1
}

# Read GitHub's JSON with the JavaScript built into macOS:  jget "$BODY" 'o.tag_name'
jget() {
  /usr/bin/osascript -l JavaScript -e 'function run(a) {
    let v;
    try { v = (new Function("o", "return (" + a[1] + ")"))(JSON.parse(a[0])); } catch (e) { v = undefined; }
    return v === undefined || v === null ? "" : (typeof v === "string" ? v : JSON.stringify(v));
  }' "$1" "$2" 2>/dev/null
}

# ---- the token, kept in the Keychain ----------------------------------------------------

forget_token() {
  [[ -n "$GITHUB_TOKEN" ]] && return
  /usr/bin/security delete-generic-password -s "$KEYCHAIN" >/dev/null 2>&1
  /usr/bin/security delete-generic-password -s "$OLD_KEYCHAIN" >/dev/null 2>&1
}

save_token() {
  /usr/bin/security add-generic-password -s "$KEYCHAIN" -a "$USER" -w "$1" -U >/dev/null 2>&1 && return 0
  echo "(The token couldn't be saved in your Keychain, so you'll be asked again next time.)"
  return 1
}

get_token() {
  if [[ -n "$GITHUB_TOKEN" ]]; then
    TOKEN=$GITHUB_TOKEN
    return
  fi
  TOKEN=$(/usr/bin/security find-generic-password -s "$KEYCHAIN" -w 2>/dev/null)
  [[ -n "$TOKEN" ]] && return
  # A token saved before the rename still works: keep it under the new name.
  TOKEN=$(/usr/bin/security find-generic-password -s "$OLD_KEYCHAIN" -w 2>/dev/null)
  if [[ -n "$TOKEN" ]]; then
    save_token "$TOKEN" && /usr/bin/security delete-generic-password -s "$OLD_KEYCHAIN" >/dev/null 2>&1
    return
  fi
  echo "This needs a GitHub token that can start the release workflow."
  echo "$TOKEN_HELP"
  echo
  printf "Paste the token and press Return (it won't show): "
  read -rs TOKEN
  echo
  if [[ -z "$TOKEN" ]]; then
    echo "No token, so nothing was published."
    finish 1
  fi
  save_token "$TOKEN"
}

# ---- GitHub -------------------------------------------------------------------------------

# github METHOD PATH [JSON body] [Accept]  sets CODE and BODY.
github() {
  local method=$1 path=$2 data=$3 accept=${4:-application/vnd.github+json} out
  local -a args=(-sS -X "$method" -H "Accept: $accept" -H "Authorization: Bearer $TOKEN"
    -H "X-GitHub-Api-Version: 2022-11-28" -H "User-Agent: overlay-studio-publish" -w $'\n%{http_code}')
  [[ -n "$data" ]] && args+=(-H "Content-Type: application/json" --data "$data")
  if ! out=$(/usr/bin/curl "${args[@]}" "$API$path" 2>&1); then
    echo "Couldn't reach GitHub (${out##*: }). Check the internet connection and run this again."
    finish 1
  fi
  CODE=${out##*$'\n'}
  BODY=${out%$'\n'*}
  case $CODE in
    401)
      forget_token
      echo "GitHub didn't accept the saved token (it may have expired), so it was removed. Run this again to enter a new one."
      finish 1
      ;;
    403)
      if [[ "$BODY" == *"rate limit"* ]]; then
        echo "GitHub is limiting requests right now. Try again in a few minutes."
        finish 1
      fi
      forget_token
      echo "The token isn't allowed to do that (GitHub said 403), so it was removed. Make a new one and run this again."
      echo "$TOKEN_HELP"
      finish 1
      ;;
  esac
}

runs() {
  github GET "/repos/$REPO/actions/workflows/$WORKFLOW/runs?event=workflow_dispatch&branch=main&per_page=20"
}

# ---- publishing ---------------------------------------------------------------------------

echo "Publish Overlay Studio"
echo
get_token

github GET "/repos/$REPO/commits/main"
if [[ $CODE != 200 ]]; then
  echo "Couldn't read main on $REPO (GitHub said $CODE)."
  finish 1
fi
SHA=$(jget "$BODY" 'o.sha')
SUBJECT=$(jget "$BODY" 'o.commit.message.split("\n")[0]')

github GET "/repos/$REPO/contents/app/Cargo.toml?ref=main" "" application/vnd.github.raw+json
MAIN_VERSION=$(print -r -- "$BODY" | sed -n 's/^version = "\([0-9.]*\)"/\1/p' | head -1)

github GET "/repos/$REPO/releases/latest"
LATEST=""
[[ $CODE == 200 ]] && LATEST=$(jget "$BODY" 'o.tag_name')
LATEST=${LATEST#v}

# The choices: the version main asks for, if it's ahead of the latest release
# (like 2.0.0 after Overlay Relay 1.2.0), otherwise the next fix, feature or
# big change.
newer() { [[ -n "$1" && "$1" != "$2" ]] && is-at-least "$2" "$1" }
typeset -a CHOICES LABELS
if [[ -z "$LATEST" ]] || newer "$MAIN_VERSION" "$LATEST"; then
  CHOICES=("${MAIN_VERSION:-1.0.0}")
  LABELS=("")
else
  parts=("${(@s:.:)LATEST}")
  CHOICES=("${parts[1]}.${parts[2]}.$((parts[3] + 1))" "${parts[1]}.$((parts[2] + 1)).0" "$((parts[1] + 1)).0.0")
  LABELS=("fixes" "new features" "a big change")
fi

echo "From main: ${SHA[1,7]} “$SUBJECT”"
if [[ -n "$LATEST" ]]; then
  echo "The latest release is $LATEST."
else
  echo "This is the first release."
fi
echo

if [[ -n "$OS_PUBLISH_VERSION" ]]; then
  VERSION=${OS_PUBLISH_VERSION#v}
else
  echo "Which version is this?"
  for i in {1..${#CHOICES}}; do
    echo "  $i) ${CHOICES[$i]}${LABELS[$i]:+   (${LABELS[$i]})}"
  done
  OTHER=$(( ${#CHOICES} + 1 ))
  echo "  $OTHER) Another version"
  printf "Type a number and press Return [1]: "
  read -r PICK
  PICK=${PICK:-1}
  if [[ "$PICK" == "$OTHER" ]]; then
    printf "Version (like 2.3.0): "
    read -r VERSION
    VERSION=${VERSION#v}
  elif [[ "$PICK" == <-> && "$PICK" -ge 1 && "$PICK" -le ${#CHOICES} ]]; then
    VERSION=${CHOICES[$PICK]}
  else
    echo "That isn't one of the choices. Nothing was published."
    finish 1
  fi
fi

if [[ ! "$VERSION" =~ '^[0-9]+\.[0-9]+\.[0-9]+$' ]]; then
  echo "“$VERSION” isn't a version like 2.0.1. Nothing was published."
  finish 1
fi
if [[ -n "$LATEST" ]] && ! newer "$VERSION" "$LATEST"; then
  echo "$VERSION isn't newer than $LATEST, the latest release. Nothing was published."
  finish 1
fi
github GET "/repos/$REPO/releases/tags/v$VERSION"
if [[ $CODE == 200 ]]; then
  echo "Overlay Studio $VERSION is already published:"
  echo "  $(jget "$BODY" 'o.html_url')"
  finish 0
fi

echo
if [[ -n "$OS_PUBLISH_YES" ]]; then
  ANSWER=y
else
  printf "Publish Overlay Studio $VERSION? Type y and press Return: "
  read -r ANSWER
fi
if [[ "$ANSWER" != [yY]* ]]; then
  echo "Nothing was published."
  finish 0
fi

runs
BEFORE=" $(jget "$BODY" 'o.workflow_runs.map(r => r.id).join(" ")') "
ASKED=$(date +%s)
github POST "/repos/$REPO/actions/workflows/$WORKFLOW/dispatches" "{\"ref\":\"main\",\"inputs\":{\"publish\":\"true\",\"version\":\"$VERSION\"}}"
if [[ $CODE != 204 ]]; then
  echo "GitHub didn't start the release (it said $CODE: $(jget "$BODY" 'o.message'))."
  finish 1
fi

# GitHub doesn't say which run it started: find the new one.
RUN=""
for _ in {1..40}; do
  sleep $(( POLL < 3 ? POLL : 3 ))
  runs
  for id in ${(f)"$(jget "$BODY" "o.workflow_runs.filter(r => Date.parse(r.created_at) / 1000 >= $ASKED - 120).map(r => r.id).join('\n')")"}; do
    if [[ "$BEFORE" != *" $id "* ]]; then
      RUN=$id
      break
    fi
  done
  [[ -n "$RUN" ]] && break
done
if [[ -z "$RUN" ]]; then
  echo "GitHub accepted the request, but the run didn't show up. Check https://github.com/$REPO/actions"
  finish 1
fi
RUN_URL="https://github.com/$REPO/actions/runs/$RUN"

echo
echo "GitHub is building and testing $VERSION on a Mac. This takes about 15 minutes."
echo "You can close this window: the release still goes out once the tests pass."
echo
echo "  $RUN_URL"
echo

label_for() {
  case $1 in
    "Test the engine"*) echo "Running the tests" ;;
    "Build the app") echo "Building the app" ;;
    "Smoke test"*) echo "Testing the built app: NDI, SRT, RTMP, the display, the reader and updating" ;;
    "Publish the release") echo "Publishing the release" ;;
  esac
}

typeset -A SHOWN
WAITING_SHOWN=""
STARTED=$(date +%s)
while true; do
  github GET "/repos/$REPO/actions/runs/$RUN"
  STATUS=$(jget "$BODY" 'o.status')
  CONCLUSION=$(jget "$BODY" 'o.conclusion')
  if [[ "$STATUS" == (queued|waiting|pending) ]]; then
    if [[ -z "$WAITING_SHOWN" ]]; then
      echo "  Waiting for a Mac (another build of main may be finishing first)…"
      WAITING_SHOWN=1
    fi
  else
    github GET "/repos/$REPO/actions/runs/$RUN/jobs"
    for step in ${(f)"$(jget "$BODY" 'o.jobs.flatMap(j => j.steps || []).filter(s => s.status !== "queued" && s.conclusion !== "skipped").map(s => s.name).join("\n")')"}; do
      label=$(label_for "$step")
      if [[ -n "$label" && -z "${SHOWN[$label]}" ]]; then
        SHOWN[$label]=1
        elapsed=$(( $(date +%s) - STARTED ))
        printf "  %d:%02d  %s…\n" $(( elapsed / 60 )) $(( elapsed % 60 )) "$label"
      fi
    done
  fi
  [[ "$STATUS" == completed ]] && break
  if (( $(date +%s) - STARTED > 3600 )); then
    echo "Still going after an hour. Check $RUN_URL"
    finish 1
  fi
  sleep $POLL
done

echo
if [[ "$CONCLUSION" == success ]]; then
  github GET "/repos/$REPO/releases/tags/v$VERSION"
  if [[ $CODE != 200 ]]; then
    echo "The run finished, but there's no v$VERSION release. Check $RUN_URL"
    finish 1
  fi
  echo "Published Overlay Studio $VERSION"
  echo "  $(jget "$BODY" 'o.html_url')"
  echo
  echo "Installed copies offer the update within six hours, or right away from Settings → Updates → Check now."
  finish 0
fi
github GET "/repos/$REPO/actions/runs/$RUN/jobs"
FAILED=$(jget "$BODY" '(o.jobs.flatMap(j => j.steps || []).find(s => s.conclusion === "failure") || {}).name')
if [[ "$CONCLUSION" == cancelled ]]; then
  echo "The run was cancelled. Nothing was published."
else
  echo "The run stopped${FAILED:+ at “$FAILED”}. Nothing was published."
fi
echo "  $RUN_URL"
finish 1
