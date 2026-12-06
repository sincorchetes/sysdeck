//! `/etc/gshadow`, where the machine has one, kept in step with `/etc/group`: a line for each group
//! (`name:password:admins:members`). The rules about what may be done are those of
//! [`super::apply`], which has been asked first; this only does the same thing to the other file.

use super::{Edit, Refusal};

/// The new text of `/etc/gshadow` once `edit` is done. A group that has no line there is left as
/// it is, since the machine does not keep one for it.
pub fn apply(text: &str, edit: &Edit) -> Result<String, Refusal> {
    let lines: Vec<&str> = text.split_inclusive('\n').collect();
    match edit {
        Edit::Create { name } => {
            let mut out = text.to_owned();
            if !out.is_empty() && !out.ends_with('\n') {
                out.push('\n');
            }
            if !lines.iter().any(|l| line_name(l) == Some(name)) {
                out.push_str(&format!("{name}:!::\n"));
            }
            Ok(out)
        }
        Edit::Delete { name } => Ok(lines
            .iter()
            .filter(|l| line_name(l) != Some(name))
            .copied()
            .collect()),
        Edit::Add { group, user } => change(&lines, group, |m| {
            if !m.contains(&user.as_str()) {
                m.push(user);
            }
        }),
        Edit::Remove { group, user } => change(&lines, group, |m| m.retain(|x| x != user)),
    }
}

fn line_name(line: &str) -> Option<&str> {
    line.split(':').next().filter(|n| !n.is_empty())
}

fn change<'a>(
    lines: &[&'a str],
    group: &str,
    edit: impl Fn(&mut Vec<&'a str>),
) -> Result<String, Refusal> {
    let mut out = String::new();
    for line in lines {
        let fields: Vec<&str> = line.trim_end_matches('\n').split(':').collect();
        if fields.len() == 4 && fields[0] == group {
            let mut members: Vec<&str> = fields[3].split(',').filter(|m| !m.is_empty()).collect();
            edit(&mut members);
            out.push_str(&format!(
                "{}:{}:{}:{}\n",
                fields[0],
                fields[1],
                fields[2],
                members.join(",")
            ));
        } else {
            out.push_str(line);
        }
    }
    Ok(out)
}
