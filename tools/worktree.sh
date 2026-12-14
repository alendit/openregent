#!/usr/bin/env bash
#
# A worktree that builds warm: its own target/, copied from the main
# checkout's, and the untracked .env.
#
#   tools/worktree.sh <slug>   new worktree .worktrees/<slug> on a new
#                              branch <slug> from main; prints its path
#   tools/worktree.sh --here   seed the worktree you are in (one made some
#                              other way)
#   tools/worktree.sh --create  Claude Code's WorktreeCreate hook: as <slug>,
#                              the slug from the JSON on stdin
#   tools/worktree.sh --remove  Claude Code's WorktreeRemove hook: removes
#                              the worktree, keeps its branch
#
#  main checkout                      worktree
#    target/debug ──cp --reflink──►     target/debug   (deps stay fresh)
#    .env         ──cp ───────────►     .env
#
# `cp -a` keeps file times, so cargo counts the copied dependencies as
# built; only the workspace's own crates rebuild. On a copy-on-write
# filesystem (btrfs, XFS) the copy is near instant and shares disk blocks;
# elsewhere it is a plain copy. Existing files are left alone.

set -euo pipefail

usage() {
    echo "usage: tools/worktree.sh <slug> | --here | --create | --remove" >&2
    exit 2
}

[[ $# -eq 1 ]] || usage

main=$(dirname -- "$(git rev-parse --path-format=absolute --git-common-dir)")

# Copies .env and the debug build into worktree $1, unless already there.
seed() {
    local wt=$1

    if [[ -f $main/.env && ! -e $wt/.env ]]; then
        cp -- "$main/.env" "$wt/.env" >&2
    fi

    # Only debug: agents build nothing else, and a plain copy stays smaller.
    if [[ -d $main/target/debug && ! -e $wt/target/debug ]]; then
        mkdir -p -- "$wt/target"
        cp -a --reflink=auto -- "$main/target/debug" "$wt/target/debug"
        cp -a -- "$main/target/CACHEDIR.TAG" "$wt/target/" 2>/dev/null || true
    elif [[ ! -d $main/target/debug ]]; then
        echo "worktree: no $main/target/debug to copy; first build is cold" >&2
    fi
}

# A new worktree .worktrees/$1 on branch $1, seeded; prints its path,
# alone on stdout (the hook reads it).
create() {
    local wt
    wt=$main/.worktrees/$1
    git -C "$main" worktree add -q "$wt" -b "$1" main >&2
    seed "$wt"
    echo "$wt"
}

case $1 in
    --create)
        create "$(jq -er .name)"
        ;;
    --remove)
        # Fails on uncommitted changes: they stay for the user. The branch
        # stays too: merging decides its fate.
        git -C "$main" worktree remove "$(jq -er .worktree_path)" >&2
        ;;
    --here)
        here=$(git rev-parse --show-toplevel)
        [[ $here != "$main" ]] || {
            echo "worktree: --here is for a worktree, not the main checkout" >&2
            exit 1
        }
        seed "$here"
        ;;
    -*)
        usage
        ;;
    *)
        create "$1"
        ;;
esac
