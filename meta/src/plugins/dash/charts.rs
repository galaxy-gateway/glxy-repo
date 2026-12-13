//! Text charts for repos and worktrees: weekly activity cells, worktree
//! strips and tier bars. Pure functions over scanned data.

use super::scan::Item;
use super::view::{bar, spark};

/// Weeks of history the activity charts cover.
pub const WEEKS: usize = 12;
/// The least a project's busiest week can scale to, so one commit in a quiet
/// project does not fill a whole cell.
pub const MIN_TOP: u64 = 4;

/// Commit timestamps as per-week counts, oldest week first, the last bucket
/// being the week ending at `now`.
pub fn weekly_buckets(stamps: &[u64], now: u64) -> Vec<u64> {
    let mut weeks = vec![0; WEEKS];
    for &stamp in stamps {
        let ago = (now.saturating_sub(stamp) / (7 * 86_400)) as usize;
        if ago < WEEKS {
            weeks[WEEKS - 1 - ago] += 1;
        }
    }
    weeks
}

/// One heatmap cell: a dot for none, then four shades up to `top`.
fn shade(n: u64, top: u64) -> char {
    if n == 0 || top == 0 {
        return '·';
    }
    ['░', '▒', '▓', '█'][((n * 4).div_ceil(top) as usize).clamp(1, 4) - 1]
}

/// A heatmap row: one shaded cell per week, scaled to the busiest week of any project.
pub fn heat_row(weekly: &[u64], top: u64) -> String {
    weekly.iter().map(|&n| shade(n, top)).collect()
}

/// `title  ████ 14` lines, bars scaled to the largest count.
pub fn tier_bars(counts: &[(String, usize)]) -> Vec<String> {
    let top = counts.iter().map(|(_, n)| *n).max().unwrap_or(0).max(1);
    let width = counts.iter().map(|(t, _)| t.len()).max().unwrap_or(0);
    counts
        .iter()
        .map(|(title, n)| format!("{title:<width$}  {} {n}", bar(*n as f64 / top as f64)))
        .collect()
}

/// A project's non-default worktrees: `feat/x █  fix/y ▅●  docs`. A bar shows
/// the unpushed commits (scaled to the tallest here), nothing when there are
/// none, and `●` marks a dirty tree. Empty when there are no worktrees.
pub fn worktree_strip(items: &[&Item]) -> String {
    let own: Vec<&&Item> = items
        .iter()
        .filter(|i| !i.is_default && !i.path.is_empty())
        .collect();
    let heights: Vec<char> = spark(&own.iter().map(|i| i.unpushed as f64).collect::<Vec<_>>())
        .chars()
        .collect();
    own.iter()
        .zip(heights)
        .map(|(i, h)| {
            let bar = if i.unpushed > 0 {
                format!(" {h}")
            } else {
                String::new()
            };
            format!("{}{bar}{}", i.branch, if i.dirty > 0 { "●" } else { "" })
        })
        .collect::<Vec<_>>()
        .join("  ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plugins::dash::scan::Section;

    fn tree(branch: &str, unpushed: u64, dirty: u64) -> Item {
        Item {
            project: "p".into(),
            branch: branch.into(),
            path: format!("p/{branch}"),
            is_default: branch == "main",
            dirty,
            unpushed,
            has_upstream: true,
            date: String::new(),
            pr: None,
            section: Section::Idle,
        }
    }

    #[test]
    fn commits_land_in_their_week() {
        let now = 100 * 7 * 86_400;
        let weeks = weekly_buckets(
            &[now, now - 3 * 86_400, now - 8 * 86_400, now - 200 * 86_400],
            now,
        );
        assert_eq!(weeks.len(), WEEKS);
        assert_eq!((weeks[WEEKS - 1], weeks[WEEKS - 2]), (2, 1));
        assert_eq!(weeks.iter().sum::<u64>(), 3);
    }

    #[test]
    fn heat_shades_scale_to_the_top() {
        assert_eq!(heat_row(&[0, 1, 2, 3, 4], 4), "·░▒▓█");
    }

    #[test]
    fn tier_bars_scale_to_the_largest() {
        let lines = tier_bars(&[("active".into(), 8), ("dormant".into(), 4)]);
        assert_eq!(lines[0], "active   ████████ 8");
        assert_eq!(lines[1], "dormant  ████ 4");
    }

    #[test]
    fn strip_skips_main_and_marks_dirty() {
        let (a, b, c) = (
            tree("main", 0, 0),
            tree("feat/x", 4, 0),
            tree("fix/y", 2, 1),
        );
        assert_eq!(worktree_strip(&[&a, &b, &c]), "feat/x █  fix/y ▅●");
        assert_eq!(worktree_strip(&[&a]), "");
    }

    #[test]
    fn clean_worktrees_show_no_bar() {
        let (a, b) = (tree("docs", 0, 0), tree("wip", 0, 2));
        assert_eq!(worktree_strip(&[&a, &b]), "docs  wip●");
    }
}
