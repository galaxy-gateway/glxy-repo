# Cloning: SSH, HTTPS, and credentials

`meta git clone`, `meta git update`, `meta git sync` and `meta repo add` clone
through libgit2, but they reach remotes the way the `git` CLI does. If
`git clone <url>` works on your machine, `meta` should too.

- [What meta reads from your setup](#what-meta-reads-from-your-setup)
- [Choosing SSH or HTTPS](#choosing-ssh-or-https)
- [Setup](#setup)
- [Troubleshooting](#troubleshooting)

## What meta reads from your setup

| Setting | Effect |
|---|---|
| `url.<base>.insteadOf` | Rewrites the URL before cloning, longest match wins, exactly one rewrite (no chaining) |
| `url.<base>.pushInsteadOf` | Reported when cloning; `origin` keeps the URL you wrote, so `git push` and `meta git push` apply it |
| `credential.helper` (any scope) | HTTPS credentials come from `git credential fill`, so `gh auth git-credential`, `osxkeychain`, `manager`, `store` and URL-scoped helpers all work |
| ssh-agent | Offered first for SSH (`SSH_AUTH_SOCK`; Pageant on Windows), which covers 1Password, Secretive and other agents |
| `~/.ssh/config` | `Host` patterns, `HostName`, `Port`, `User`, `IdentityFile` and `Include` are honored, so aliases like `github-work:org/repo.git` and `ssh.github.com:443` setups work |
| `~/.ssh/id_ed25519`, `id_ecdsa`, `id_rsa`, `id_dsa` | Offered last, after the agent and the config keys |

After a clone, `remote.origin.url` is the URL you wrote, the same as
`git clone` leaves it, so the `git` CLI applies your rewrites and
`~/.ssh/config` at use time. The exception is a clone that switched to HTTPS
(below): `origin` then holds the HTTPS URL that worked.

## Choosing SSH or HTTPS

There are three modes:

| Mode | What happens |
|---|---|
| `auto` (default) | Clone the URL as written. If SSH to a known forge fails (connection, handshake, or every identity rejected), retry once over HTTPS and say so |
| `https` | Turn SSH URLs into HTTPS before cloning |
| `ssh` | Clone the URL as written and never fall back |

Known forges for the automatic fallback: github.com (and ssh.github.com),
gitlab.com (and altssh.gitlab.com), bitbucket.org (and altssh.bitbucket.org),
codeberg.org and git.sr.ht. A `~/.ssh/config` alias counts as the host its
`HostName` names. In `https` mode, any SSH host is mapped to
`https://<host>/<path>`.

Pick a mode with, highest precedence first:

1. A flag on `meta git clone`, `update` or `sync`: `--https` or `--ssh`
2. The environment: `METAREPO_GIT_PROTOCOL=https` (or `ssh`, `auto`)
3. The workspace config, which applies to everyone who clones that workspace:

   ```json
   { "git": { "protocol": "https" } }
   ```

   or `meta config set git.protocol https` (the value is checked against
   `auto`, `ssh` and `https`, and `meta config list` shows the setting).

## Setup

### Over HTTPS (works where port 22 is blocked)

```bash
gh auth login           # or any other credential helper
gh auth setup-git       # makes git (and meta) use gh for github.com
meta git clone --https git@github.com:org/workspace.git
```

To make every SSH URL use HTTPS for both `git` and `meta`, add a rewrite once:

```bash
git config --global url.https://github.com/.insteadOf git@github.com:
```

### Over SSH

```bash
ssh -T git@github.com   # must greet you by name
meta git clone git@github.com:org/workspace.git
```

Keys with a passphrase must be loaded into ssh-agent (`ssh-add`); `meta` does
not prompt for passphrases. A key with a custom name needs an `IdentityFile`
line for the host in `~/.ssh/config`, or to be in the agent.

## Troubleshooting

### `Could not reach github.com over SSH`

The SSH connection itself failed, typically because outbound port 22 is
blocked (corporate networks, CI, cloud sandboxes). In `auto` mode a known
forge is retried over HTTPS for you; this message means the mode was `ssh` or
the host is not a known forge. Use `--https`, `METAREPO_GIT_PROTOCOL=https`,
an `insteadOf` rewrite, or SSH over port 443:

```
Host github.com
    HostName ssh.github.com
    Port 443
```

### `SSH authentication to <host> failed`

The message lists every identity offered and why each was skipped or
rejected, for example:

```
SSH authentication to github.com failed for git@github.com:org/repo.git
  Tried:
    - ssh-agent: skipped, SSH_AUTH_SOCK is not set
    - /home/me/.ssh/work (IdentityFile in ~/.ssh/config) as git: rejected
    - default keys: none of id_ed25519, id_ecdsa, id_rsa, id_dsa exist in /home/me/.ssh
```

Check that `ssh -T git@<host>` works, that the key is added to your account,
and that a passphrase-protected key is in the agent.

### `HTTPS authentication to <host> failed`

No credential helper had credentials for the URL, or the server rejected
them. Check `git credential fill` (type `url=https://github.com/org/repo.git`
and an empty line) and `gh auth status`. Terminal prompts are turned off while
cloning, so credentials must come from a helper.

### The clone used a different URL than I typed

`meta` prints `Using <url> (from url.<base>.insteadOf)` when a rewrite
applies, and `Using HTTPS: <url>` in `https` mode. List your rewrites with
`git config --get-regexp 'url\..*insteadof'`.

### Not covered yet

- `IdentitiesOnly yes` in `~/.ssh/config` is not read, so ssh-agent is still
  offered first and may authenticate as a different account than the
  `IdentityFile` you configured ([#242](https://github.com/galaxy-gateway/glxy-repo/issues/242)).
- `Match` blocks in `~/.ssh/config` are skipped, and `IdentityAgent` and
  `ProxyCommand`/`ProxyJump` are not used: libgit2 talks to the agent in
  `SSH_AUTH_SOCK` and connects directly.
- `meta git pull`, `push` and `fetch` run the `git` CLI, so they already use
  your full git and SSH setup; the HTTPS fallback applies to clones only.
