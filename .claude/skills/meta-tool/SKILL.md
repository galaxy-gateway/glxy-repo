---
name: meta-cli
description: This skill should be used when the user asks about "meta commands", "metarepo", "meta exec", "meta worktree", "meta repo", "meta git", "meta run", "managing multiple repositories", "multi-repo management", or discusses workspace operations across git repositories. Provides comprehensive guidance for using the meta CLI tool.
version: 0.11.0
---

# Meta CLI Reference

The `meta` CLI is a powerful multi-project management tool for managing multiple git repositories as a unified workspace.

## Quick Reference

### Global Flags

| Flag | Short | Description |
|------|-------|-------------|
| `--version` | `-v` | Print version information |
| `--experimental` | `-x` | Enable experimental features declared by external plugins |
| `--non-interactive` | | Non-interactive mode: 'fail' or 'defaults' |

### Common Project Selection Flags

These flags are available on most commands that operate on projects:

| Flag | Short | Description |
|------|-------|-------------|
| `--project` | `-p` | Single project to operate on |
| `--projects` | | Comma-separated list of projects |
| `--all` | `-a` | Operate on all projects |
| `--include-only` | | Only include projects matching patterns |
| `--exclude` | | Exclude projects matching patterns |
| `--existing-only` | | Only iterate over existing projects |
| `--git-only` | | Only iterate over git repositories |

### Execution Flags

| Flag | Description |
|------|-------------|
| `--parallel` | Execute commands in parallel |
| `--no-progress` | Disable progress indicators (CI environments) |
| `--streaming` | Show output as it happens (legacy behavior) |
| `--include-main` | Include the main meta repository |

---

## Command Reference

### `meta init`

Initialize a new meta repository in the current directory.

```bash
meta init                  # writes .metarepo (JSON, idempotent)
meta init --format yaml    # writes .metarepo.yaml
meta init --format toml    # writes .metarepo.toml
meta init --with-skill     # also installs the bundled Claude Code skill
meta init --repair         # restore missing artifacts without rewriting config
meta init --force          # overwrite existing config with defaults
```

Idempotent by default: an existing recognized config file (`.metarepo`,
`.meta`, `.metarepo.{json,yaml,yml,toml}`) is left alone; only missing
artifacts (`.gitignore` patterns, optional skill) are added.

---

### `meta git` - Git Operations

#### `meta git clone <url>`

Clone a meta repository and all child repositories.

```bash
meta git clone https://github.com/user/meta-workspace.git
meta git clone --https git@github.com:user/meta-workspace.git
```

Aliases: `c`

Options: `--depth <N>`, `--https` (turn SSH URLs into HTTPS), `--ssh` (never
fall back to HTTPS). Without either flag, `METAREPO_GIT_PROTOCOL` or
`git.protocol` in `.metarepo` decides; the default retries over HTTPS when SSH
to a known forge fails. Clones honor `insteadOf` rewrites, credential helpers,
ssh-agent and `~/.ssh/config`. `meta git update` and `meta git sync` take the
same `--https` / `--ssh` flags.

#### `meta git status`

Show git status across all repositories.

```bash
meta git status
```

Aliases: `st`, `s`

#### `meta git update`

Clone missing repositories defined in `.meta`.

```bash
meta git update
```

Aliases: `up`, `u`

#### `meta git pull`

Pull latest changes for every repository in scope. Skips dirty trees and
branches with no upstream. Bare projects pull each managed worktree.
Parallel by default; use `--sequential` for one-at-a-time. `--shallow`
re-truncates depth-tracked clones after pull.

```bash
meta git pull
meta git pull --skip-main
meta git pull --shallow
```

Aliases: `p`

#### `meta git push`

Push the current branch of every repository that has an upstream. Dirty
trees are still pushed. Bare projects push from each managed worktree.

```bash
meta git push
meta git push --skip-main
meta git push --exclude vendor,docs
```

Aliases: `ps`

#### `meta git fetch`

Fetch remotes for every repository. Bare roots are fetched in place (no
worktree expansion). Dirty trees are not skipped.

```bash
meta git fetch
meta git fetch --skip-main
```

Aliases: `f`

#### `meta git checkout <branch>`

Switch every repository in scope to the given branch. Skips dirty trees.
Bare projects check out inside each managed worktree. Pass `-b` / `--create`
to create the branch when missing.

```bash
meta git checkout main
meta git checkout feature/auth
meta git checkout -b feature/new
meta git switch develop
```

Aliases: `co`, `switch`, `sw`

Shared fan-out flags on pull/push/fetch/checkout: `--parallel` (default),
`--sequential`, `--skip-main`, `--include-only`, `--exclude`.

---

### `meta repo` - Project Management

#### `meta repo add [path] [source]`

Add a project to the workspace.

```bash
# Clone from URL
meta repo add myproject https://github.com/user/repo.git

# Import existing local directory as symlink
meta repo add myproject ../external-repo

# Interactive mode (no arguments)
meta repo add
```

Aliases: `import`, `i`, `a`

**Flags:**

| Flag | Short | Description |
|------|-------|-------------|
| `--recursive` | `-r` | Recursively import nested meta repositories |
| `--max-depth` | | Maximum depth for recursive imports (default: 3) |
| `--flatten` | | Import nested projects at root level |
| `--no-recursive` | | Disable recursive import |
| `--init-git` | | Auto-initialize git if not a repo |
| `--bare` | | Clone as bare repository with worktree structure |

#### `meta repo list`

List all projects in the workspace (tree view by default).

```bash
meta repo list           # Tree view
meta repo list --flat    # Flat list with details
meta repo list --minimal # Just project names
```

Aliases: `ls`, `l`

#### `meta repo tree`

Display project hierarchy as a tree (same as `list` without flags).

```bash
meta repo tree
```

#### `meta repo update`

Update all projects (pull latest changes).

```bash
meta repo update
meta repo update --recursive
```

Aliases: `pull`

#### `meta repo remove [name]`

Remove a project from the workspace.

```bash
meta repo remove myproject
meta repo remove myproject --force  # Force removal, delete directory
```

Aliases: `rm`, `r`

#### `meta repo rename <old_name> <new_name>`

Rename a project in the workspace.

```bash
meta repo rename old-name new-name
```

Aliases: `mv`, `move`

#### `meta repo convert-to-bare <project>`

Convert a normal repository to bare repository with worktrees.

```bash
meta repo convert-to-bare myproject
```

#### `meta repo check [--fix]`

Report drift between the workspace config and the working tree, exiting
non-zero when any is found (usable as a CI or pre-commit lint). Pass `--fix`
to apply the fixable corrections: add missing `.gitignore` entries for
remote-backed projects, and promote any `local:` project whose repo has
gained a remote (rewrite its `.meta` entry to the remote URL and ignore it).

```bash
meta repo check          # report drift
meta repo check --fix    # apply the fixable corrections
```

---

### `meta exec` - Execute Commands

Execute commands across multiple repositories.

```bash
# Run in current project context
meta exec pwd

# Run in all projects
meta exec --all git status

# Run in specific project
meta exec -p myproject npm install

# Run in parallel
meta exec --all --parallel npm test

# Filter projects
meta exec --all --include-only "frontend*" npm build
meta exec --all --exclude "legacy*" npm test
```

Aliases: `e`, `x`

**Flags:**

| Flag | Short | Description |
|------|-------|-------------|
| `--project` | `-p` | Single project |
| `--projects` | | Comma-separated list |
| `--all` | `-a` | All projects |
| `--include-only` | | Include patterns (comma-separated) |
| `--exclude` | | Exclude patterns (comma-separated) |
| `--existing-only` | | Only existing directories |
| `--git-only` | | Only git repositories |
| `--parallel` | | Execute in parallel |
| `--include-main` | | Include main meta repository |
| `--no-progress` | | Disable progress indicators |
| `--streaming` | | Show output as it happens |

---

### `meta run` - Run Scripts

Run project-specific scripts defined in `.meta`.

```bash
# Run script in current project or all with the script
meta run test

# Run in specific project
meta run test --project foo

# Run in all projects
meta run build --all

# Run in parallel
meta run deploy --parallel

# List available scripts
meta run --list
meta run list
```

**Flags:**

| Flag | Short | Description |
|------|-------|-------------|
| `--project` | `-p` | Single project |
| `--projects` | | Comma-separated list |
| `--all` | `-a` | All projects |
| `--parallel` | | Run in parallel |
| `--env` | `-e` | Set environment variable (KEY=VALUE) |
| `--list` | `-l` | List available scripts |
| `--existing-only` | | Only existing directories |
| `--git-only` | | Only git repositories |
| `--no-progress` | | Disable progress indicators |
| `--streaming` | | Show output as it happens |

---

### `meta config` - Configuration Management

Manage `.meta` configuration files.

#### `meta config edit`

Edit config with interactive TUI.

```bash
meta config edit
meta config edit --file path/to/.meta
```

Alias: `e`

#### `meta config show`

Display current configuration.

```bash
meta config show               # JSON (default)
meta config show --format yaml
meta config show --format toml
```

#### `meta config get <key>`

Get a specific config value.

```bash
meta config get default_bare
meta config get projects.myproject.url
```

#### `meta config set <key> <value>`

Set a specific config value.

```bash
meta config set default_bare true
```

#### `meta config validate`

Validate `.meta` file structure.

```bash
meta config validate
meta config validate --file path/to/.meta
```

---

### Repo labels

Label repos, then narrow any multi-repo command with the global `--label` / `--exclude-label` flags.

```bash
meta repo label add api backend rust     # add labels (remove / rm, list / ls)
meta --label backend git status          # only repos labelled backend
meta --label backend --label rust exec -- cargo test   # repeat the flag = all of
meta --label web,docs run build          # comma list = any of
meta --exclude-label legacy git pull     # everything except legacy
meta --label @workspace exec -- meta git status   # built-in label: nested workspaces
```

Labels narrow the current scope (directory-aware, `-w`, `--all`, `--projects`); they never widen it.

---

### `meta dash` - Workspace Dashboard

One read of the whole workspace, whatever directory it is run from: each project's tier (the `active`, `maintained` and `dormant` labels) and git state, branches in flight with their pull requests and checks, open issues, Claude Code sessions, and what they cost. Needs `gh` for pull requests and issues and `claude` for sessions; each is skipped with a note when missing.

```bash
meta dash                      # interactive dashboard (a plain summary when piped)
meta dash --summary            # projects by tier, tier moves due, drift from the GitHub account
meta dash --json               # everything it reads, for scripts
meta dash --json --no-github   # local state only, no network (also --no-sessions, --no-cost)
meta dash --retier             # apply the tier moves due: the labels, and the README's Tier column
meta dash --retier --commit    # the same, as one commit (never pushes)
```

A project with work in flight is due `active`; with none, `maintained` after 90 days without a commit and `dormant` after 180. Moves are only reported until `--retier`.

In the dashboard: `1`-`7` change view, Enter attaches a session or (twice) starts work on an issue in a new worktree, `p` sends a session a prompt, `x` finishes a branch, `b` lists a project's remote branches, `?` shows every key. In Galaxy Terminal with `[control] enable = true`, sessions open in panes beside it.

---

### `meta workspace` - Workspaces (alias: `ws`)

Create and list workspaces, including nested ones.

```bash
meta workspace init                 # initialize the current directory (same as meta init)
meta ws init teams/payments         # create a nested child workspace and register it here
meta ws list                        # nested workspaces in scope, one per line

# Run a command in only the nested workspaces
meta exec --projects "$(meta ws list | paste -sd, -)" -- git status
```

`meta repo` is the project management command (`meta project` is an alias) and `meta wt` is an alias for `meta worktree`.

---

### `meta worktree` - Worktree Management

Git worktree management across workspace projects.

#### `meta worktree add <branch> [commit]`

Create worktrees for selected projects.

```bash
# Smart branch detection
meta worktree add feature-123

# Create from specific branch
meta worktree add feature-123 --from origin/main

# Single project
meta worktree add feature-123 --project containers

# All projects
meta worktree add feature-123 --all

# Force create new branch
meta worktree add -b feature-123
```

Aliases: `create`, `new`

**Flags:**

| Flag | Short | Description |
|------|-------|-------------|
| `--from` | `-f` | Starting point (e.g., origin/main, HEAD) |
| `--project` | `-p` | Single project |
| `--projects` | | Comma-separated list |
| `--all` | `-a` | All projects |
| `--create-branch` | `-b` | Create a new branch |
| `--path` | | Custom path suffix for worktree directory |
| `--no-hooks` | | Skip worktree_init command |

#### `meta worktree remove <branch>`

Remove worktrees from selected projects.

```bash
meta worktree remove feature-123
meta worktree remove feature-123 --all --force
```

Aliases: `rm`, `delete`

**Flags:**

| Flag | Short | Description |
|------|-------|-------------|
| `--project` | `-p` | Single project |
| `--projects` | | Comma-separated list |
| `--all` | `-a` | All projects |
| `--force` | `-f` | Force removal with uncommitted changes |

#### `meta worktree list`

List all worktrees across the workspace.

```bash
meta worktree list
meta worktree list --verbose
```

Aliases: `ls`, `l`

#### `meta worktree prune`

Remove stale worktrees that no longer exist.

```bash
meta worktree prune
meta worktree prune --dry-run
```

---

### External Plugin Commands

`rules` and `mcp` ship as external plugin crates (`metarepo-plugin-rules`, `metarepo-plugin-mcp`). Install them with `meta plugin install rules` / `meta plugin install mcp` (or `cargo install`) and pin them under `plugins` in `.meta`; they then appear as ordinary `meta` subcommands with no `-x` flag.

### `meta rules` (external plugin)

Enforce project file structure rules.

#### `meta rules check`

Check project structure against configured rules.

```bash
meta rules check
meta rules check --project myproject
meta rules check --fix  # Auto-fix violations
```

Aliases: `c`, `chk`

#### `meta rules init`

Initialize rules configuration file.

```bash
meta rules init
meta rules init --output .rules.yaml
meta rules init --project myproject
```

#### `meta rules list`

List all configured rules.

```bash
meta rules list
meta rules list --project myproject
```

Aliases: `ls`, `l`

#### `meta rules docs`

Show documentation for creating and using rules.

```bash
meta rules docs
meta rules docs directory
meta rules docs component
```

#### `meta rules create`

Create a new rule.

```bash
meta rules create directory src --required
meta rules create component "src/components/*" --structure "index.ts,styles.css"
meta rules create file "*.ts" --requires "test:*.test.ts"
```

#### `meta rules status`

Show rules status for all projects.

```bash
meta rules status
```

#### `meta rules copy <project>`

Copy workspace rules to a specific project.

```bash
meta rules copy myproject
```

---

### `meta plugin` (stable)

Manage external metarepo plugins (list, remove, update, verify).

```bash
meta plugin list
meta plugin update
meta plugin verify
meta plugin remove example
```
---

### `meta mcp` (external plugin)

Manage MCP (Model Context Protocol) servers.

#### `meta mcp add <name> <command> [args]`

Add a saved MCP server configuration.

```bash
meta mcp add playwright npx -- --yes @modelcontextprotocol/server-playwright
meta mcp add myserver /path/to/server --workdir /project --env "KEY=value"
```

#### `meta mcp list`

List saved MCP server configurations.

```bash
meta mcp list
```

#### `meta mcp remove <name>`

Remove a saved MCP server configuration.

```bash
meta mcp remove playwright
```

#### `meta mcp connect <name>`

Connect to an MCP server and show its info.

```bash
meta mcp connect playwright
```

#### `meta mcp list-tools <name>`

List tools from an MCP server.

```bash
meta mcp list-tools playwright
```

#### `meta mcp list-resources <name>`

List resources from an MCP server.

```bash
meta mcp list-resources playwright
```

#### `meta mcp call-tool <name> <tool> [--args JSON]`

Call a tool on an MCP server.

```bash
meta mcp call-tool playwright browser_navigate --args '{"url": "https://example.com"}'
```

#### `meta mcp serve`

Run Metarepo as an MCP server exposing CLI tools.

```bash
meta mcp serve
```

#### `meta mcp config`

Print MCP configuration for VS Code or Claude Desktop.

```bash
meta mcp config
```

---

## Common Workflows

### Initial Setup

```bash
# Clone an existing meta workspace
meta git clone https://github.com/org/workspace.git
cd workspace
meta git update  # Clone all child repos

# Or initialize a new workspace
mkdir my-workspace && cd my-workspace
git init
meta init
meta repo add frontend https://github.com/org/frontend.git
meta repo add backend https://github.com/org/backend.git
```

### Feature Branch Workflow

```bash
# Create worktrees for a feature across projects
meta worktree add feature-auth --from origin/main --all

# Work in the worktree
cd ../my-workspace-feature-auth
meta exec --all git status

# Remove worktrees when done
meta worktree remove feature-auth --all
```

### Running Tests Across Projects

```bash
# Run tests in all projects
meta exec --all npm test

# Run tests in parallel
meta exec --all --parallel npm test

# Run only in projects matching pattern
meta exec --all --include-only "service*" npm test
```

### CI/CD Integration

```bash
# Non-interactive mode for CI
meta --non-interactive defaults git update

# Disable progress bars
meta exec --all --no-progress npm ci
meta exec --all --no-progress --parallel npm run build
```

---

## Configuration Reference

### Config filenames and formats

The workspace config can live under any of the following names; format is
detected from the filename:

| Filename | Format |
|----------|--------|
| `.metarepo` | JSON (new canonical name) |
| `.metarepo.json` | JSON |
| `.metarepo.yaml` / `.metarepo.yml` | YAML |
| `.metarepo.toml` | TOML |
| `.meta` | JSON (legacy, fully supported) |

If two or more recognized files coexist in the same directory, every command
errors out — pick one via `--config <path>`, run `meta config migrate`, or
remove the duplicate. The global `--config` flag (or `METAREPO_CONFIG` env
var) bypasses discovery entirely.

Convert between formats with `meta config migrate <json|yaml|toml>` —
`--replace` deletes the original, `--force` overwrites an existing
destination, `--to <path>` chooses a non-default destination.

### Config File Format

```json
{
  "projects": {
    "frontend": {
      "url": "git@github.com:org/frontend.git"
    },
    "backend": {
      "url": "git@github.com:org/backend.git",
      "branch": "develop"
    },
    "shared": {}
  },
  "scripts": {
    "test": "npm test",
    "build": "npm run build"
  },
  "default_bare": true,
  "nested": {
    "recursive_import": true,
    "max_depth": 3
  },
  "plugins": {
    "custom": "^1.0.0"
  }
}
```

---

## Skill Maintenance

### How to Check for CLI Updates

When this skill may need updates:

1. Check current version: `meta --version`
2. Compare with skill version in frontmatter (currently 0.11.0)
3. If version differs, review source files for changes

### Source Files to Check

- `meta/Cargo.toml` - Version number
- `meta/src/cli.rs` - Global CLI flags
- `meta/src/plugins/*/plugin.rs` - Individual command implementations

### Known Version Changes

See `references/CHANGELOG_NOTES.md` for version history and breaking changes.

### Experimental Features Status

| Feature | Status | Notes |
|---------|--------|-------|
| `rules` | Experimental | Project structure enforcement (`-x`) |
| `mcp` | Experimental | MCP server / gateway (`-x`) |
| `plugin` | Stable | External plugin management (no longer requires `-x`) |
| `skill` / `module` | Stable | Agent/extension surface (see docs/PRODUCT.md) |

Experimental commands require `-x` or `--experimental`. Product boundaries:
multi-repo CLI (default) vs agent/extension profile — see `docs/PRODUCT.md`.
