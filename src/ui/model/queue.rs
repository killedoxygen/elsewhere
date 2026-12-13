//! Only resolve the transfer rows requested by GPUI's visible range.
pub use crate::app::Group;
use crate::app::Jobs;

#[derive(Debug, PartialEq, Eq)]
pub enum Item {
    Header(Group, usize),
    Job(usize),
}

pub fn len(list: &Jobs) -> usize {
    list.len()
        + Group::ORDER
            .into_iter()
            .filter(|&g| !list.group(g).is_empty())
            .count()
}

pub fn item(list: &Jobs, mut row: usize) -> Option<Item> {
    for group in Group::ORDER {
        let indices = list.group(group);
        let n = indices.len();
        if n == 0 {
            continue;
        }
        if row == 0 {
            return Some(Item::Header(group, n));
        }
        if row <= n {
            let position = if group == Group::Finished {
                n - row
            } else {
                row - 1
            };
            return indices.get(position).map(Item::Job);
        }
        row -= n + 1;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::{Job, Status};
    use crate::{
        files::Kind,
        transfer::{Node, Transfer},
    };

    #[test]
    fn reviews_stay_visible_while_finished_copies_show_newest_first() {
        let task = Transfer::new(
            Node::Local("in".into()),
            Node::Local("out".into()),
            Kind::File,
        );
        let jobs = [
            Status::Waiting,
            Status::Failed("review".into()),
            Status::Done,
            Status::Running,
            Status::Done,
        ]
        .map(|status| Job {
            status,
            ..Job::new(Transfer::new(
                task.from.clone(),
                task.to.clone(),
                Kind::File,
            ))
        });
        let jobs = Jobs::from(Vec::from(jobs));
        assert_eq!(len(&jobs), 8);
        use Item::{Header, Job as Row};
        assert_eq!(
            (0..len(&jobs))
                .filter_map(|i| item(&jobs, i))
                .collect::<Vec<_>>(),
            [
                Header(Group::Failed, 1),
                Row(1),
                Header(Group::Active, 2),
                Row(0),
                Row(3),
                Header(Group::Finished, 2),
                Row(4),
                Row(2)
            ]
        );
        assert_eq!(item(&jobs, 8), None);
    }
}
