//! Where the names over the spikes of a graph go: all of them are shown, none over another.

/// The room between two names.
const NAME_GAP: f32 = 10.0;

/// A name as it is set over the graph.
#[derive(Debug, Clone, PartialEq)]
pub struct PlacedName {
    pub center: f32,
    pub text: String,
}

#[derive(Debug)]
struct Cluster {
    name: String,
    count: usize,
    last: f32,
    left: f32,
    right: f32,
    shown: String,
}

pub fn text_width(text: &str, char_width: f32) -> f32 {
    text.chars().count() as f32 * char_width
}

fn cut(text: &str, room: usize) -> String {
    if text.chars().count() <= room {
        return text.to_owned();
    }
    let kept: String = text.chars().take(room.saturating_sub(1)).collect();
    format!("{kept}\u{2026}")
}

fn counted(name: &str, count: usize) -> String {
    if count > 1 {
        format!("{name} \u{d7}{count}")
    } else {
        name.to_owned()
    }
}

/// Sets the names over their spikes from right to left. Equal names that would overlap become one
/// with a count; a different one moves left as far as there is room and is cut after that. With no
/// room left at all it shares the label of its neighbour, so no spike goes unnamed.
pub fn place_names(
    spikes: &[(f32, &str)],
    left: f32,
    right: f32,
    char_width: f32,
) -> Vec<PlacedName> {
    let mut sorted = spikes.to_vec();
    sorted.sort_by(|a, b| b.0.total_cmp(&a.0));
    let mut placed: Vec<Cluster> = Vec::new();
    for (center, name) in sorted {
        let mut count = 1;
        let first = center;
        let mut last = center;
        while let Some(neighbour) = placed.last() {
            let width = text_width(&counted(name, count), char_width);
            let end = ((first + last) / 2.0 + width / 2.0)
                .min(right)
                .max(left + width);
            if neighbour.name != name || end + NAME_GAP <= neighbour.left {
                break;
            }
            count += neighbour.count;
            last = neighbour.last;
            placed.pop();
        }
        let limit = placed.last().map_or(right, |next| next.left - NAME_GAP);
        let mut shown = counted(name, count);
        let mut width = text_width(&shown, char_width);
        let mut end = ((first + last) / 2.0 + width / 2.0).min(limit);
        if end - width < left {
            let room = ((limit - left) / char_width).floor().max(0.0) as usize;
            if width > limit - left {
                if room < 2 {
                    if let Some(neighbour) = placed.pop() {
                        let joined = format!("{shown}, {}", neighbour.shown);
                        let shared = ((neighbour.right - left) / char_width).floor().max(1.0);
                        let text = cut(&joined, shared as usize);
                        placed.push(Cluster {
                            left: neighbour.right - text_width(&text, char_width),
                            right: neighbour.right,
                            name: joined,
                            count: 1,
                            last: neighbour.last,
                            shown: text,
                        });
                        continue;
                    }
                }
                shown = cut(&shown, room.max(1));
                width = text_width(&shown, char_width);
            }
            end = left + width;
        }
        placed.push(Cluster {
            name: name.to_owned(),
            count,
            last,
            left: end - width,
            right: end,
            shown,
        });
    }
    placed
        .into_iter()
        .map(|cluster| PlacedName {
            center: (cluster.left + cluster.right) / 2.0,
            text: cluster.shown,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const CHAR: f32 = 10.0;

    fn texts(names: &[PlacedName]) -> Vec<&str> {
        names.iter().map(|name| name.text.as_str()).collect()
    }

    #[test]
    fn no_spike_no_name() {
        assert!(place_names(&[], 0.0, 100.0, CHAR).is_empty());
    }

    #[test]
    fn equal_names_that_overlap_become_one_with_a_count() {
        let spikes = [(200.0, "cargo"), (220.0, "cargo"), (240.0, "cargo")];
        let names = place_names(&spikes, 0.0, 500.0, CHAR);
        assert_eq!(texts(&names), ["cargo \u{d7}3"]);
        assert_eq!(names.first().map(|name| name.center), Some(220.0));
    }

    #[test]
    fn equal_names_apart_stay_two() {
        let names = place_names(&[(100.0, "cargo"), (300.0, "cargo")], 0.0, 500.0, CHAR);
        assert_eq!(texts(&names), ["cargo", "cargo"]);
    }

    #[test]
    fn a_different_name_moves_left_of_its_neighbour() {
        let names = place_names(&[(200.0, "rustc"), (210.0, "cargo")], 0.0, 500.0, CHAR);
        assert_eq!(texts(&names), ["cargo", "rustc"]);
        assert_eq!(names.last().map(|name| name.center), Some(150.0));
    }

    #[test]
    fn a_name_without_room_is_cut() {
        let names = place_names(&[(40.0, "spotlight"), (80.0, "cargo")], 0.0, 500.0, CHAR);
        assert_eq!(texts(&names), ["cargo", "spo\u{2026}"]);
    }

    #[test]
    fn a_name_with_no_room_at_all_shares_the_label_of_its_neighbour() {
        let names = place_names(&[(5.0, "rustc"), (10.0, "cargo")], 0.0, 50.0, CHAR);
        assert_eq!(texts(&names), ["rust\u{2026}"]);
        let wide = place_names(&[(5.0, "a"), (40.0, "compiler")], 0.0, 80.0, CHAR);
        assert_eq!(texts(&wide), ["a, comp\u{2026}"]);
    }
}
