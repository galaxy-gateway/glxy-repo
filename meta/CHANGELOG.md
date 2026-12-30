# Changelog

All notable changes to this project are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Added

- *(dash)* the workspace's own repository is asked about too: its open issues appear in Issues and its pull requests on the Board, under the root folder's name. It is not a project, so it has no tier and Enter on one of its issues does not start a worktree (#230)

## [0.87.0] - 2026-12-14

### Added

- *(dash)* the Projects view charts the workspace. Tier bars lead the view and `meta dash --summary`, each project row carries 12 weeks of commit activity as shaded cells (scaled per project), and a worktree strip shows each extra worktree's unpushed commits and a dot when it is dirty. `meta dash --json` has a `weekly` series per project (#246)
- *(git)* `git.protocol` is a declared setting (`auto`, `ssh`, `https`), so `meta config set` validates it and `meta config list` shows it (#238)
- *(git)* clones can use HTTPS instead of SSH. `--https` on `meta git clone`, `update` and `sync` turns SSH URLs into HTTPS ones, `--ssh` keeps SSH and never falls back, and the same choice can be made with `METAREPO_GIT_PROTOCOL` or `git.protocol` in `.metarepo`. By default, a clone whose SSH connection or authentication to github.com, gitlab.com, bitbucket.org, codeberg.org or git.sr.ht fails is retried once over HTTPS and says so. Setup and troubleshooting are in `docs/CLONING.md` (#238)
- *(git)* SSH clones offer ssh-agent first, then the `IdentityFile` keys `~/.ssh/config` lists for the host, then the default key names, and they dial the `HostName`, `Port` and `User` the config gives an alias, so `github-work:` aliases and `ssh.github.com:443` setups work. A failed SSH login lists every identity offered and why each was skipped or rejected (#237)

### Changed

- *(release)* `make publish-dry` runs one workspace `cargo publish --dry-run --workspace --no-verify`, so sibling crates resolve locally instead of from the crates.io index. `metarepo-plugin-mcp` and `metarepo-plugin-rules` set `publish = false` and are not packaged

### Fixed

- *(git)* clones honor `url.<base>.insteadOf` and credential helpers. An SSH URL that git config rewrites to HTTPS used to fail on private repositories with a misleading SSH error, because credentials were only ever looked for as SSH keys, and HTTPS URLs had no credentials at all. HTTPS credentials now come from `git credential fill`, so `gh auth git-credential`, `osxkeychain`, `manager` and the rest work, and `origin` keeps the URL as written, like `git clone`, so `pushInsteadOf` applies on push. `meta project update` fetches the same way (#236)
- *(git)* `--https`, and the automatic HTTPS retry, are no longer undone by an `insteadOf` rule that rewrites HTTPS back to SSH: the retry is dropped with a note naming the rule, and `--https` stops with a message naming it (#239)
- *(git)* a URL holding a newline, carriage return or NUL is never sent to `git credential fill`, and a helper's credential is passed to `git credential approve` once it works and `git credential reject` when the server turns it down (#239)
- *(git)* `meta project update` keeps `refs/remotes/origin/<branch>` current for projects whose origin goes through an ssh config alias (#239)
- *(git)* a home-relative scp-like path on a self-hosted host keeps its meaning when the ssh config adds a port (`ssh://host:port/~/path`). Known forges keep an absolute path (`ssh://ssh.github.com:443/org/repo.git`), because GitHub rejects `~/org/repo.git` (#239)
- *(skill)* `meta skill steal` takes `--user` (or `-g`) to install to `~/.claude/skills`. It was `--global`, which the top-level `--workspace` flag already answers to, so every debug build of `meta` panicked on start and the tests failed (#231)
- *(deps)* `url` 2.5.9, for RUSTSEC-2026-0592 (stack overflow in `Url::origin()` on nested `blob:` URLs), which failed the security audit
- *(deps)* `pin-project-lite` 0.2.19, because 0.2.17 was yanked from crates.io and `cargo deny check` fails on yanked crates, which failed the daily security run
- *(dash)* a project GitHub gives no answer for keeps the pull requests and issues last seen of it. A timeout for one repository used to strip its pull request and check marks from the Board and its issues from Issues until the next read that worked. The footer still names the project (#225)

## [0.86.0] - 2026-11-18

### Added

- *(dash)* branches can be finished and tidied from the dashboard. `x` on a branch offers what fits it: push it and open a pull request (closing the issue it is named for), merge its pull request by squash, merge or rebase and clear up after, or clear up after a merge made elsewhere. Clearing up removes the remote branch, the worktree and the local branch, each only where the merged pull request already holds all of it. `b` on a project lists its remote branches by what became of them (merged, closed unmerged, moved on since its pull request, no pull request, open) and deletes the ones picked; merged ones start picked and only merged or closed ones can be. A remote branch is deleted only while it still points at the commit that was looked at, and each deletion is written to `~/.config/metarepo/pruned.log` with that commit so it can be put back. Everything that pushes, merges or deletes asks twice (#214)
- *(dash)* more of what the `/metarepo` mod did, in the dashboard: `f` fetches every project and `S` syncs them with `meta git sync` (asks twice); a project's detail shows its last commits and what is changed in its main worktree (`recent` and `changes` in the JSON); `o` reads the selected issue's text in a scrolling page; `m` chooses the model a started session runs on; and the sessions are asked after every half minute, so one that finishes or starts waiting on you is said at once, as a toast in Galaxy Terminal and the terminal bell elsewhere (#214)
- *(dash)* tier moves can be applied whole. `meta dash --retier` now also brings the Tier column of the README's project tables up to the config, and `--retier --commit` makes one commit of the two files, `chore(workspace): retier <names>`, never pushed. In the dashboard, the moves that are due lead the Projects view and Enter twice applies and commits them. The commit is skipped, and said why, when the config or README already had changes or the workspace is not a git repository of its own (#214)
- *(dash)* drift check. Where most projects come from one GitHub account, `meta dash` compares that account's repositories with the workspace and reports the ones not here (not archived, not empty), and the projects here that are archived there or no longer under that name. It shows above the projects in the dashboard, in the summary, and as `drift` in the JSON (#214)
- *(dash)* `p` sends a prompt to the selected session, on a session row or on a branch or issue that has one. A short list offers a prompt typed there and then, and ones made from what the branch is doing: fix the failing checks on its pull request, address its review, or check the work against the issue it is named for. The prompt is pasted into the session's pane with Galaxy Terminal's `ctl send` (0.113.0) and submitted, without moving focus. It reaches only a pane this dashboard opened, so a session is attached from here first; an older Galaxy Terminal, or another terminal, is said plainly. Enter on an issue already in flight now attaches the session at work on it (#213)
- *(dash)* the dashboard can open Claude Code sessions. Enter on a session attaches it, and Enter twice on an issue starts work on it: a branch named for the issue (`fix/435-claw-service-command`), a worktree made with `meta worktree add`, and a session there with the issue as its prompt. In Galaxy Terminal with its control socket on (`GLXY_CTL_SOCK`), sessions open in a pane beside the dashboard and a session already in a pane is focused instead of opened twice. In any other terminal, attaching hands the terminal to `claude attach` until you detach, and starting runs the session in the background (#212)
- *(dash)* `meta dash` in a terminal opens an interactive, read-only dashboard over the same data: seven views (Now, Projects, Board, Issues, Sessions, Cost, Workspaces), each grouped by tier, with a filter (`/`), foldable groups, a detail line for the selected row, mouse support, and a switch to any other workspace found near the home folder. The workspace is read in the background, git and sessions first and GitHub and cost after, and again every two minutes or on `r`, so keys never wait. Piped, or with `--summary`, it prints the plain summary as before (#211)
- *(dash)* `meta dash` reads the whole workspace once and reports it: each project's tier (the `active`, `maintained` and `dormant` labels) and git state, the branches in flight with their pull requests and checks, open issues, and the Claude Code sessions running in it. `--json` prints everything; without it, a summary by tier. `--retier` rewrites tier labels that are due a move (work in flight makes a project active; 90 and 180 days without a commit move it down), `--no-github` and `--no-sessions` skip the `gh` and `claude` CLIs. It also sums what Claude Code has cost from the session transcripts on this machine, by project, day and model, at prices listed in the binary (`--no-cost` skips it). This is the data half of the workspace dashboard (#210)

### Fixed

- *(deps)* `meta dash` uses `jiff` for local days. `chrono`, which it was first written with, is unmaintained with no patched version (RUSTSEC-2026-0543), and never shipped in a release
- *(skill)* `meta skill status` no longer says the meta-tool skill is up to date when only its version line matches. The skill changes without that line changing, so an installed copy many edits behind read as current. Status now compares the files and says when they differ; `meta skill update` already did (#221)
- *(skill)* the bundled meta-tool skill documents `meta dash`, and its changelog notes say they stop at v0.11.0. The repository's own copy under `.claude/skills/` had drifted from the bundled one and still described `rules` and `mcp` as `-x` commands; it is the bundled one again, and a test holds it there (#221)

## [0.85.0] - 2026-11-12

### Added

- *(install)* `install.sh` downloads the prebuilt binary for macOS or Linux, verifies its checksum and installs `meta` into `~/.local/bin` without sudo; `cargo binstall metarepo` metadata points at the same release archives (#185)
- *(tests)* end-to-end smoke tests drive the real binary through one happy path per core command, with stdin closed and a timeout so a stray prompt fails instead of hanging (#195)

### Fixed

- *(worktree)* `meta --non-interactive ... worktree add` for a new branch no longer waits on a starting-point prompt when stdin is an open pipe: `defaults` creates the branch from HEAD and `fail` errors naming `--from` / `-b`. The project-selection prompts in `worktree add` and `worktree remove` are also never reached under `--non-interactive` (#195)
- *(deps)* update libz-sys and tokio to clear RUSTSEC-2026-0418 and RUSTSEC-2026-0386 (#178)

### Changed

- *(cli)* `meta --help` lists commands under three headings (Core, Workspace, Agents and extensions) with the everyday commands first; no command was renamed or removed (#192)
- *(worktree)* under `--non-interactive`, `worktree remove` for a worktree that exists in several repos now errors unless `--project`, `--projects` or `--all` is given, instead of prompting
- *(release)* the release-plz workflow is removed; releases are cut by hand as described in CONTRIBUTING.md (#191)
- *(repo)* the repository moved to github.com/galaxy-gateway/glxy-repo; old links redirect

## [0.84.0] - 2026-11-10

### Added

- *(labels)* repo labels: `meta repo label add|remove|list` stores labels on a repo, and the global `--label` and `--exclude-label` flags narrow every multi-repo command to matching repos (comma list means any, repeated flag means all). Nested workspaces carry the built-in `@workspace` label. See docs/LABELS.md (#183)
- *(labels)* the label selection is sent to external plugins over the plugin protocol (`label_include`, `label_exclude` on the runtime config); `meta rules check` honors it
- *(workspace)* new `meta workspace` command (alias `ws`): `workspace init` initializes the current directory like `meta init`, `workspace init <name>` creates a nested child workspace and registers it in the parent, and `workspace list` prints the nested workspaces in scope one per line so they can be piped into `--projects`
- *(worktree)* `meta wt` is an alias for `meta worktree`

### Fixed

- *(worktree)* `meta worktree remove` passed an unsupported quiet flag to git and always failed; it also could not find a worktree by a branch name containing a slash (for example `feature/login`)
- *(worktree)* `worktree add --all` and `worktree remove --all` now skip disabled repos, as documented, and honor `--label` / `--exclude-label`
- *(run)* `meta run --all` and `-p`/`--projects` now honor `--label` / `--exclude-label`
- *(repo)* `meta repo convert-to-bare` no longer resets the aliases, scripts, env, worktree_init, enabled and depth of the converted repo; it keeps the existing entry and only sets `bare` (#184)

### Changed

- *(repo)* `meta repo` is now the name of the project management command; `meta project` remains as a visible alias, so existing scripts keep working. Help text, hints and docs show `meta repo`. The help now says plainly that a repo and a project are the same thing.

## [0.83.0] - 2026-11-06

### Added

- *(project)* `meta project add` shows a live spinner with object and byte counts while cloning, prints the duration of each step, and reports the total time (#180)
- *(project)* interactive `meta project add` asks for layout (bare or regular) and history (full or shallow), then offers Proceed, Edit options (including the project path), or Cancel before touching disk; `--yes` skips the review (#181)
- *(project)* `project add` and `project remove` list the changes made to `.meta`, `.gitignore`, and the project directory, and offer to commit the `.meta` and `.gitignore` updates. `--commit` and `--no-commit` control it non-interactively (#182)

## [0.82.0] - 2026-11-06

### Added

- *(project)* `meta project add` shows the workspace root, resolved path, source, and layout (bare or regular, depth, recursive) and asks for confirmation in an interactive terminal; `--yes` / `-y` skips it and non-interactive runs never prompt. See `docs/PROJECT_ADD.md` (#179)

### Fixed

- *(project)* Ctrl+C during `meta project add` aborts the clone and removes the partial project directory this run created, instead of leaving it behind. The same cleanup runs if creating the default worktree fails for a bare project. Pre-existing directories are never deleted (#179)
- *(project)* `meta project add` with a URL no longer registers an existing directory that is not a valid git repository (such as a leftover from an interrupted clone) and reports success; it errors and asks you to remove the directory (#179)

## [0.81.1] - 2026-10-14

### Fixed

- *(project)* `meta project rm` no longer fails with `BareRepo (-8)` on bare-repo projects: the bare repo entry from `git worktree list` is skipped when checking worktrees for uncommitted changes. `meta project rename` gets the same guard

## [0.81.0] - 2026-09-24

### Added

- *(skill)* `skill.adapt-args` accepts `{skill_dir}`, `{repo}`, `{purpose}`, and `{prompt_file}` alongside `{prompt}`. Substitution is a single pass, so a prompt that quotes a placeholder is not expanded again; `{prompt_file}` writes the prompt to a temp file that lives until the agent command exits. `docs/SKILL_TOOLS.md` has per-agent recipes for claude, codex, and opencode (#77)
- *(scripts)* `.github/scripts/babysit-prs.sh` and the `babysit-prs` skill: a read-only pass over open PRs that reports red CI with failing log tails, unanswered review threads, and reviews stalled past `--stale-hours` (default 24), with acked items remembered per head SHA so repeated `/loop` runs stay idempotent. See `docs/BABYSIT_PRS.md` (#142)

### Fixed

- *(skill)* adapt command lookup on Windows tries each `PATHEXT` extension, so shims like `claude.cmd` resolve, and backslash-separated paths are no longer searched on `PATH` (#167)
- *(security)* the nightly Security Lints job no longer fails on `clippy::mem_forget` in a test helper, and `libssh2-sys` moved off the yanked 0.3.2 so the Dependency Check job passes (#170, #161)
- *(ci)* the `.meta` pins for the in-tree `rules` and `mcp` plugins track the workspace version again, so the external-plugin smoke test stops rejecting them as a version mismatch. `make bump-version` now updates those pins and the plugin crates, and `make check-versions` fails when they drift. The two plugin lifecycle tests that exec a bash-script plugin now run on unix only (#177)
- *(test)* the skill locations tests no longer read `CLAUDE_SKILLS_HOME` from the process environment, which other tests set concurrently and made `default_dest_root_picks_the_first_existing_configured_root` flaky (#169)

## [0.80.0] - 2026-09-24

### Added

- *(output)* every multi-project run (`meta exec`, `meta run`, `meta git pull/push/fetch/checkout/sync`, `meta project update`) ends with a results table: one row per target with status (`ok`, `failed`, `skipped`, `cloned`), time, and the most useful output line, such as the pull diffstat or the error. Targets skipped during preflight (uncommitted changes, no upstream) appear as rows with the reason instead of an up-front list (#171)
- *(git)* `meta git sync` clones missing repositories and then pulls the rest, with one table at the end. It accepts the same flags as `pull`; `meta git update` stays clone-only (#172)

### Fixed

- *(exec)* `meta exec` without `--all` (directory scope, `--project`, `--projects`) now honors `--parallel`, `--include-only`, `--exclude`, `--existing-only`, and `--git-only`. These flags were silently ignored on that path

## [0.79.0] - 2026-09-17

### Added

- *(git)* `meta git branch` (alias `br`) prints the current branch of every repository in the workspace, with `--verbose` adding ahead/behind counts against the upstream. Projects that are not cloned, are not git repositories, sit on a detached HEAD, or have no commits yet are reported rather than skipped, so the output is usable from scripts and CI (#134)

### Fixed

- *(windows)* portable identifiers written into config and provenance files are now always forward-slash separated: the `file:` plugin spec in `.meta-modules`, the module path recorded for `list`/`disable`, and the skill provenance subpath. A spec written on Windows stays readable on unix, and three unit tests that failed on windows-latest now pass by construction (#145)
- *(config)* removed the ghost `plugins/containers` project entry, whose remote is an empty repository, so it no longer appears in `meta project list` or takes part in git fan-out (#135)

### Documentation

- *(security)* SECURITY.md documents how to report a suspected supply-chain compromise, separating a compromised dependency from a compromised published artifact, and records the controls that exist today (cargo audit, cargo deny, cargo geiger, SHA-pinned Actions) while marking SBOM publishing, OIDC trusted publishing, vendored release builds, and provenance attestation as planned (#53)

### Tooling

- *(scripts)* `.github/scripts/ticket-start.sh` turns an issue number into a branch, a worktree, and an in-progress label in one step, with `--dry-run` and an offline `--self-check` (#141)
- *(scripts)* `.github/scripts/triage-issue.sh` judges an open issue's priority, area, kind, and possible duplicates with TypeSafe, applying only the labels that clear a confidence threshold and leaving the rest for manual triage
- *(ci)* the nightly security workflow reuses its open tracking issue instead of filing a new one on every failing run

## [0.78.0] - 2026-09-03

### Added

- *(plugin)* takeover commands (protocol 1.3): external plugin commands declared with takeover are launched by re-invoking the plugin binary directly (exec on Unix) with argv and METAREPO_PLUGIN_CONFIG instead of wire dispatch, so long-running servers and TUIs can own stdin/stdout; groundwork for extracting the mcp plugin (#137)
- *(plugin)* takeover commands accept raw trailing arguments (flags included) and pass them through to the plugin binary verbatim, so external plugins keep their full clap surfaces

### Changed

- *(workspace)* this repository now dogfoods both extracted plugins: rules and mcp are version-pinned under plugins in .meta and resolved from ~/.cargo/bin; CI installs them with cargo install --path and smoke-tests the wire protocol and takeover exec dispatch through the meta binary on every push (#138)

- *(rules)* the rules plugin moved out of the meta binary into the external metarepo-plugin-rules crate (plugins/metarepo-plugin-rules), graduating it from experimental: install it and register it under plugins in .meta, then use meta rules without -x; every command is declared takeover so the plugin keeps its full clap surface, and the binary also runs standalone in any workspace (#132, #136)
- *(mcp)* the mcp plugin moved out of the meta binary into the external metarepo-plugin-mcp crate (plugins/metarepo-plugin-mcp), graduating it from experimental: install it and register it under plugins in .meta, then use meta mcp without -x; every command is declared takeover so serve owns stdin/stdout for the MCP stdio transport, and the binary also runs standalone (MCP client configs can point at it directly); generated client config blocks no longer emit -x (#132, #137)

### Fixed

- *(rules)* glob `*` in component, file, and naming patterns no longer crosses `/`: `src/plugins/*` matches direct children only (use `**` to recurse); previously nested directories were reported as missing component files
- *(rules)* `meta rules check` exits non-zero when error-level violations remain (warnings and info never fail), so it can gate CI

### Dogfood

- *(workspace)* this repository checks itself with the rules plugin: `.rules.yaml` at the root encodes plugin module layout, plan document naming, and a token scan; CI runs `meta rules check` as a non-blocking step (#140); stale `-x rules` / `-x mcp` references removed from README, docs, and the bundled meta-tool skill

### Packaging

- *(release)* metarepo-plugin-rules and metarepo-plugin-mcp publish to crates.io for the first time at 0.78.0; the plugin manager resolves `"rules": "0.78.0"` / `"mcp": "0.78.0"` pins from there (earlier pin examples referencing 0.77.0 never resolved because those crates were unpublished)

## [0.77.0] - 2026-07-30

### Added

- *(git)* `meta git push` — fan-out push with upstream preflight, bare worktree expansion, parallel by default
- *(git)* `meta git fetch` — fan-out fetch (bare roots, no dirty skip)
- *(git)* `meta git checkout` / `switch` — branch switch across repos with optional `-b/--create`, dirty skip
- *(docs)* dual-product identity document (`docs/PRODUCT.md`) and README surface split
- *(docs)* archive historical implementation plan under `docs/history/`

### Changed

- *(git)* shared fan-out preflight for pull/push/fetch/checkout (clean/upstream/bare policies)

## [0.76.0] - 2026-07-29 (approx)

Skill and config polish through mid/late July releases. Notable themes in the
0.54–0.76 band (not every micro-release listed):

### Added (summary of 0.54–0.76)

- *(project)* `meta project check` workspace hygiene drift; nested `project init`
- *(config)* cascade writes and run-script cascade; enum/choices picker; security toggles via config
- *(status)* interactive multi-repo dashboard with inline fetch/pull
- *(worktree)* interactive worktree manager TUI
- *(run)* interactive script picker with live per-project output
- *(tui)* shared tree-shell and keybindings in meta-core
- *(skill)* configurable audit rules, dest roots; honor `[skill] dest` for bundled skill
- *(git)* shallow clone (`--depth`) and `pull --shallow` re-truncation
- *(config)* disable projects via `enabled` / disabled list

### Fixed

- *(config)* preserve unknown top-level `.meta` blocks for external plugin settings
- *(git)* shallow re-truncate after pull (not before) to avoid divergent-branch failures
- *(plugins)* Windows executable extension resolution for plugin binaries

## [0.53.x] - 2026-06

### Added

- *(security)* supply-chain threat model document
- *(skill)* steal/add from git ref; refuse clobber of modified skills on update
- *(mcp)* gateway phases: workspace pin, progressive meta-tools, tool promotion, allowlist hosting

## [0.42.0 – 0.51.0] - 2026-06

### Added

- *(config)* nested config cascade (reads); catalog-driven config TUI CRUD
- *(plugin)* subprocess plugins declare settings over protocol
- *(help)* man-page-style `helpDescription` sections
- *(module)* `meta module` system bundling plugins and skills
- *(skill)* scan/audit/locations/steal; skills.sh search/add

## [0.27.0 – 0.41.0] - 2026-05 – 2026-06

### Added

- *(skill)* full Claude skill lifecycle tooling
- *(config)* extensible plugin settings via `meta config list/get/set`
- *(scoping)* directory-aware scope, `--workspace` / `--root` (epic)

## [0.20.0 – 0.26.0] - 2026-05

### Added

- *(plugin)* protocol v1, metarepo-plugin-sdk, manifest plugins, cross-language templates
- *(plugin)* install/list/remove/update, version pins and integrity lockfile
- *(init)* multi-format config (JSON/YAML/TOML), idempotent init
- *(worktree)* context-aware commands, path repair

## [0.17.0](https://github.com/galaxy-gateway/glxy-repo/compare/v0.13.0...v0.17.0) - 2026-05-14

### Added

- *(init)* idempotent meta init
- *(worktree)* repair command for moved worktrees; context-aware commands
- *(security)* harden config and plugin trust boundaries (v0.14.0)

## [0.13.0](https://github.com/galaxy-gateway/glxy-repo/compare/v0.12.0...v0.13.0) - 2026-04-23

### Added

- *(ci)* release-plz for automated release PRs and publishing
- *(tests)* security test suite against real metarepo APIs (v0.12.2)
- *(git)* dirty-tree detection on `meta git pull` (v0.12.1)

### Fixed

- *(ci)* resolve CI and security workflow issues

---

Older releases: see git tags (`v0.2.0` … `v0.13.0`). Detailed per-commit history
is available via `git log` and GitHub releases.
