use super::*;
use crate::{
    transfer::{Node, Pool},
    workspace::compare::{Scope, Visibility, scan},
};
use std::fs;

#[tokio::test]
async fn individual_directions_survive_group_selection_and_partial_submission() -> anyhow::Result<()>
{
    let a = tempfile::tempdir()?;
    let b = tempfile::tempdir()?;
    for (folder, contents) in [(a.path(), "first"), (b.path(), "second")] {
        fs::create_dir_all(folder.join("top/deeper"))?;
        for name in ["top/a", "top/deeper/b", "top/.private"] {
            fs::write(folder.join(name), contents)?;
        }
    }
    let mut plan = scan(
        Node::Local(a.path().into()),
        Node::Local(b.path().into()),
        Pool::new(),
        Visibility {
            local: true,
            remote: false,
        },
    )
    .await?;
    // A hidden counterpart must never be treated as a missing destination.
    assert_eq!(plan.rows.len(), 2);
    assert_eq!(plan.rows[0].relative, "top/a");
    assert_eq!(plan.rows[1].relative, "top/deeper/b");

    let mut table = Table::default();
    table.load(&plan);
    table.expand(&plan, 0);
    assert_eq!(table.lines, [Line::Root(0), Line::Child(0), Line::Child(1)]);
    table.tick(&mut plan, &[0], Side::Local, true);
    table.tick(&mut plan, &[1], Side::Remote, true);
    for (i, side) in [Side::Local, Side::Remote].into_iter().enumerate() {
        assert_eq!(table.lines[0].choices(&plan, side), [i]);
        assert_eq!(table.totals(side).offered.iter().collect::<Vec<_>>(), [i]);
        assert_eq!(
            table.totals(side).replacements.iter().collect::<Vec<_>>(),
            [i]
        );
    }
    let tasks = plan.jobs(Scope::Both);
    assert_eq!(tasks.len(), 2);
    assert!(tasks.iter().all(|t| {
        t.guard
            .as_ref()
            .is_some_and(|g| g.source.is_some() && g.destination.is_some())
    }));
    assert_eq!(tasks[0].to, Node::Local(b.path().join("top/a")));
    assert_eq!(tasks[1].to, Node::Local(a.path().join("top/deeper/b")));

    plan.sent(Scope::From(Side::Local));
    table.load(&plan);
    table.expand(&plan, 0);
    assert_eq!(table.lines, [Line::Root(0), Line::Child(0)]);
    assert_eq!(plan.rows[0].relative, "top/deeper/b");
    assert_eq!(
        table
            .totals(Side::Remote)
            .replacements
            .iter()
            .collect::<Vec<_>>(),
        [0]
    );
    Ok(())
}

#[tokio::test]
async fn repeated_changes_match_a_full_recount() -> anyhow::Result<()> {
    let a = tempfile::tempdir()?;
    let b = tempfile::tempdir()?;
    for i in 0..155 {
        for (root, content, omit) in [(a.path(), "here", 0), (b.path(), "there", 1)] {
            if i % 5 == omit {
                continue;
            }
            let dir = root.join(format!("project-{}", i % 7));
            fs::create_dir_all(&dir)?;
            fs::write(dir.join(i.to_string()), content)?;
        }
    }
    let mut plan = scan(
        Node::Local(a.path().into()),
        Node::Local(b.path().into()),
        Pool::new(),
        Default::default(),
    )
    .await?;
    let mut table = Table::default();
    table.load(&plan);
    let mut rng = fastrand::Rng::with_seed(287);
    for _ in 0..500 {
        let row = rng.usize(0..plan.rows.len());
        let other = rng.usize(0..plan.rows.len());
        let side = if rng.bool() {
            Side::Local
        } else {
            Side::Remote
        };
        table.tick(&mut plan, &[row, usize::MAX, row, other], side, rng.bool());
        let mut full = Table::default();
        full.load(&plan);
        assert_eq!(table.groups, full.groups);
        for side in [Side::Local, Side::Remote] {
            let (x, y) = (table.totals(side), full.totals(side));
            assert_eq!((x.count, x.bytes()), (y.count, y.bytes()));
            assert!(x.offered.iter().eq(y.offered.iter()));
            assert!(x.replacements.iter().eq(y.replacements.iter()));
        }
    }
    Ok(())
}
