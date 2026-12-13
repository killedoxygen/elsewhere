//! Separate decisions from the files still moving, even for long batches.
use crate::app::{Job, Status};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Group {
    Review,
    Active,
    Paused,
    Finished,
}

pub struct Section {
    pub group: Group,
    pub indices: Vec<usize>,
}

pub fn sections(list: &[Job]) -> Vec<Section> {
    let mut groups =
        [Group::Review, Group::Active, Group::Paused, Group::Finished].map(|group| Section {
            group,
            indices: Vec::new(),
        });
    for (index, job) in list.iter().enumerate() {
        let group = match job.status {
            Status::Conflict(_) | Status::Failed(_) => Group::Review,
            Status::Waiting | Status::Running => Group::Active,
            Status::Paused => Group::Paused,
            Status::Done | Status::Canceled => Group::Finished,
        };
        groups[group as usize].indices.push(index);
    }
    groups[Group::Finished as usize].indices.reverse();
    groups
        .into_iter()
        .filter(|s| !s.indices.is_empty())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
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
            ..Job::new(task.clone())
        });
        let sections = sections(&jobs);
        assert_eq!(sections.len(), 3);
        assert_eq!(sections[0].indices, [1]);
        assert_eq!(sections[1].indices, [0, 3]);
        assert_eq!(sections[2].indices, [4, 2]);
    }
}
