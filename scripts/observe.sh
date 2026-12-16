#!/usr/bin/env bash
# A summary of what bots did in one or more Forge homes, for the observer pass
# (docs/trials/observer.md): stalls, ask storms, token burn, repeated refusals and
# failed runs. It reads each factory's database read-only and calls no model.
#
#   scripts/observe.sh HOME...      e.g. /Users/onur/git/forge-dogfood/home
#
# Each HOME is a FORGE_HOME folder; every factory database in it is read. Homes are
# required on purpose: the script never falls back to $FORGE_HOME or to the default
# home, which is the Forge Onur uses, and it refuses that folder if it's named.
# OBSERVE_DAILY_CAP (default 3000000) is the token cap the homes share each day.
#
# What it prints is short fields and counts, never a step's output or a whole
# payload: commands and errors are cut to 80 characters, since bots wrote them.
set -euo pipefail

if [ $# -eq 0 ]; then
    echo "usage: scripts/observe.sh HOME..." >&2
    exit 2
fi

real_home="$HOME/Library/Application Support/forge"
cap="${OBSERVE_DAILY_CAP:-3000000}"
stale_minutes=30
days=$(mktemp)
trap 'rm -f "$days"' EXIT

query() {
    sqlite3 -readonly -header -column "$1" "$2"
}

summarize() {
    local db=$1
    echo
    echo "## $db"
    echo
    echo "### Runs by status"
    query "$db" "select status, count(*) as runs from runs group by status order by runs desc;"
    echo
    echo "### Stalled (no change for ${stale_minutes} min)"
    query "$db" "
        select number as run, bot, status, coalesce(wait_reason, '') as reason,
               (strftime('%s','now') * 1000 - updated_at) / 60000 as minutes
        from runs
        where status in ('queued','running','waiting','suspended','interrupted')
          and strftime('%s','now') * 1000 - updated_at > ${stale_minutes} * 60000
        order by updated_at;"
    query "$db" "
        select id as approval, kind, requested_by as bot,
               (strftime('%s','now') * 1000 - created_at) / 60000 as minutes
        from approvals
        where status = 'pending'
          and strftime('%s','now') * 1000 - created_at > ${stale_minutes} * 60000
        order by id;"
    echo
    echo "### Failed or cancelled (last 20)"
    query "$db" "
        select number as run, bot, status, substr(coalesce(error, ''), 1, 80) as error
        from runs where status in ('failed','cancelled','rejected')
        order by number desc limit 20;"
    echo
    echo "### Tokens (last 15 runs; cached is part of input)"
    query "$db" "
        select r.number as run, r.bot, r.status,
               r.tokens_in + r.tokens_out as tokens, r.budget_tokens as budget,
               (r.tokens_in + r.tokens_out) * 100 / max(r.budget_tokens, 1) as pct,
               r.tokens_cached * 100 / max(r.tokens_in, 1) as cached_pct,
               r.tokens_out as output,
               (select count(*) from run_steps s where s.run_id = r.id and s.kind = 'tool_call') as tools,
               (select count(*) from permission_decisions d where d.run_id = r.id and d.outcome = 'ask') as asks
        from runs r order by r.number desc limit 15;"
    echo
    echo "### Ask storms (5 or more asks in a run)"
    query "$db" "
        select r.number as run, r.bot, count(*) as asks
        from permission_decisions d join runs r on r.id = d.run_id
        where d.outcome = 'ask' group by r.id having asks >= 5 order by asks desc;"
    echo
    echo "### Asked again (same target in 2 or more runs)"
    query "$db" "
        select capability, substr(target, 1, 80) as target,
               count(distinct run_id) as runs, count(*) as asks
        from permission_decisions where outcome = 'ask'
        group by capability, target having runs >= 2 order by runs desc, asks desc limit 20;"
    echo
    echo "### Refused more than once"
    query "$db" "
        select capability, substr(target, 1, 80) as target, count(*) as times
        from permission_decisions where outcome = 'deny'
        group by capability, target having times >= 2 order by times desc limit 20;"
    echo
    echo "### Asks you said no to"
    query "$db" "
        select kind, substr(coalesce(json_extract(payload, '$.command'),
                                     json_extract(payload, '$.tool'), ''), 1, 80) as what,
               count(*) as rejected
        from approvals where status = 'rejected'
        group by kind, what order by rejected desc limit 20;"
    echo
    echo "### Tool calls that failed"
    query "$db" "
        select substr(coalesce(tool, ''), 1, 80) as tool, count(*) as failed
        from run_steps where kind = 'tool_call' and status in ('failed','unknown')
        group by tool order by failed desc;"
    echo
    echo "### Events in the last 24 hours"
    query "$db" "
        select kind, count(*) as events from events
        where ts > (strftime('%s','now') - 86400) * 1000
        group by kind order by events desc;"
    sqlite3 -readonly "$db" "
        select date(created_at / 1000, 'unixepoch', 'localtime'), sum(tokens_in + tokens_out)
        from runs group by 1;" >>"$days"
}

for home in "$@"; do
    if [ ! -d "$home" ]; then
        echo "observe: $home isn't a folder" >&2
        exit 2
    fi
    if [ -d "$real_home" ] && [ "$(cd "$home" && pwd -P)" = "$(cd "$real_home" && pwd -P)" ]; then
        echo "observe: $home is the Forge Onur uses; name a development or dogfood home" >&2
        exit 2
    fi
    found=0
    for db in "$home"/factories/*/forge.db; do
        [ -f "$db" ] || continue
        found=1
        summarize "$db"
    done
    if [ "$found" -eq 0 ]; then
        echo "observe: no factory database in $home" >&2
    fi
done

echo
echo "## Tokens per day, all homes (cap ${cap}; by the day a run started)"
echo
sort "$days" | awk -F'|' -v cap="$cap" '
    { total[$1] += $2 }
    END {
        n = 0
        for (d in total) keys[++n] = d
        for (i = 1; i <= n; i++) for (j = i + 1; j <= n; j++)
            if (keys[j] < keys[i]) { t = keys[i]; keys[i] = keys[j]; keys[j] = t }
        start = n > 7 ? n - 6 : 1
        for (i = start; i <= n; i++)
            printf "%s  %9d  %3d%%%s\n", keys[i], total[keys[i]], total[keys[i]] * 100 / cap,
                (total[keys[i]] > cap ? "  over the cap" : "")
    }'
