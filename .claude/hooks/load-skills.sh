#!/bin/sh
# SessionStart hook: tells Claude to load the filemar UI skill and the four Rust skills before anything else.
cat <<'JSON'
{"hookSpecificOutput":{"hookEventName":"SessionStart","additionalContext":"filemar session start: before answering the first request (and again after a compaction or /clear), load these five skills with the Skill tool, in one go: filemar-ui, anthropic-skills:rust-engineer, anthropic-skills:rust-best-practices, anthropic-skills:rust-patterns, anthropic-skills:rust-async-patterns."}}
JSON
