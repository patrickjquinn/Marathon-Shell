//! Blocked domains: a sorted, newline-separated text with each line's start,
//! about 6 MB for a quarter of a million domains. A domain blocks its
//! subdomains too, as the wildcard lists intend.

/// Fewer domains than this is a broken download, not a list.
pub const MIN_DOMAINS: usize = 10_000;

#[derive(Default)]
pub struct Blocklist {
    text: String,
    starts: Vec<u32>,
}

impl Blocklist {
    /// A list from one domain per line; comments, blanks and invalid lines
    /// are skipped. `None` when too few domains remain.
    pub fn parse(source: &str) -> Option<Self> {
        let mut domains: Vec<String> = source.lines().filter_map(domain).collect();
        domains.sort_unstable();
        domains.dedup();
        (domains.len() >= MIN_DOMAINS).then(|| Self::sorted(domains.join("\n")))
    }

    /// A list from `parse`'s own output, as saved.
    pub fn load(text: String) -> Option<Self> {
        let list = Self::sorted(text);
        let ordered = list.lines().zip(list.lines().skip(1)).all(|(a, b)| a < b);
        (ordered && list.len() >= MIN_DOMAINS).then_some(list)
    }

    fn sorted(text: String) -> Self {
        let starts = std::iter::once(0)
            .chain(text.match_indices('\n').map(|(i, _)| i + 1))
            .filter_map(|i| u32::try_from(i).ok())
            .collect();
        Self { text, starts }
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn len(&self) -> usize {
        if self.text.is_empty() {
            0
        } else {
            self.starts.len()
        }
    }

    fn line(&self, i: usize) -> &str {
        let start = self.starts[i] as usize;
        let end = self
            .starts
            .get(i + 1)
            .map_or(self.text.len(), |&e| e as usize - 1);
        &self.text[start..end]
    }

    fn lines(&self) -> impl Iterator<Item = &str> {
        (0..self.len()).map(|i| self.line(i))
    }

    fn contains(&self, name: &str) -> bool {
        let (mut lo, mut hi) = (0, self.len());
        while lo < hi {
            let mid = lo + (hi - lo) / 2;
            match self.line(mid).cmp(name) {
                std::cmp::Ordering::Less => lo = mid + 1,
                std::cmp::Ordering::Greater => hi = mid,
                std::cmp::Ordering::Equal => return true,
            }
        }
        false
    }

    /// `name` or a domain it is under is listed.
    pub fn blocks(&self, name: &str) -> bool {
        suffixes(name).any(|s| self.contains(s))
    }
}

/// `name` and each domain it is under: a.b.c, b.c, c.
pub fn suffixes(name: &str) -> impl Iterator<Item = &str> {
    std::iter::successors(Some(name), |n| n.split_once('.').map(|(_, rest)| rest))
}

/// A list line or a lookup's name as a lower-case domain, without the root dot.
pub fn domain(line: &str) -> Option<String> {
    let name = line.trim().trim_end_matches('.').to_ascii_lowercase();
    let valid = !name.is_empty()
        && name.len() <= 253
        && name.contains('.')
        && name.split('.').all(|label| {
            !label.is_empty()
                && label.len() <= 63
                && label
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
        });
    valid.then_some(name)
}

/// What someone typed to allow a site, as its domain: a link's host, or the
/// domain itself.
pub fn site(typed: &str) -> Option<String> {
    let rest = typed.trim();
    let rest = rest.split_once("://").map_or(rest, |(_, r)| r);
    let host = rest.split(['/', '?', '#']).next()?;
    let host = host.rsplit_once('@').map_or(host, |(_, h)| h);
    let host = host.split(':').next()?;
    domain(host.strip_prefix("*.").unwrap_or(host))
}

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "tests")]
mod tests {
    use super::*;

    fn list(extra: &[&str]) -> Blocklist {
        let mut source: Vec<String> = (0..MIN_DOMAINS)
            .map(|i| format!("filler{i}.example"))
            .collect();
        source.extend(extra.iter().map(|s| (*s).to_owned()));
        source.push("# comment".into());
        source.push(String::new());
        Blocklist::parse(&source.join("\n")).unwrap()
    }

    #[test]
    fn a_domain_blocks_itself_and_what_is_under_it() {
        let l = list(&["ads.example.com", "tracker.net"]);
        assert!(l.blocks("ads.example.com"));
        assert!(l.blocks("x.ads.example.com"));
        assert!(l.blocks("tracker.net"));
        assert!(l.blocks("a.b.tracker.net"));
        assert!(!l.blocks("example.com"));
        assert!(!l.blocks("www.example.com"));
        assert!(!l.blocks("nottracker.net"));
        assert!(!l.blocks("net"));
    }

    #[test]
    fn a_short_or_broken_download_is_no_list() {
        assert!(Blocklist::parse("ads.example.com\n").is_none());
        assert!(Blocklist::parse("<html>error</html>").is_none());
        assert!(Blocklist::load("b.com\na.com".into()).is_none());
    }

    #[test]
    fn a_saved_list_loads_as_it_was() {
        let l = list(&["ads.example.com"]);
        let back = Blocklist::load(l.text().to_owned()).unwrap();
        assert_eq!(back.len(), l.len());
        assert!(back.blocks("ads.example.com"));
        assert!(back.blocks("filler0.example"));
        assert!(back.blocks(&format!("filler{}.example", MIN_DOMAINS - 1)));
    }

    #[test]
    fn duplicates_and_case_fold_into_one() {
        let l = list(&[
            "Ads.Example.COM.",
            "ads.example.com",
            "bad domain",
            "single",
        ]);
        assert_eq!(l.len(), MIN_DOMAINS + 1);
    }

    #[test]
    fn a_typed_site_becomes_its_domain() {
        assert_eq!(
            site("https://www.Example.com/a?b").as_deref(),
            Some("www.example.com")
        );
        assert_eq!(site(" example.com ").as_deref(), Some("example.com"));
        assert_eq!(site("*.example.com").as_deref(), Some("example.com"));
        assert_eq!(
            site("user@host.example.org:8080/x").as_deref(),
            Some("host.example.org")
        );
        assert_eq!(site("localhost"), None);
        assert_eq!(site("not a site"), None);
        assert_eq!(site(""), None);
    }

    #[test]
    fn suffixes_walk_to_the_top() {
        assert_eq!(suffixes("a.b.c").collect::<Vec<_>>(), ["a.b.c", "b.c", "c"]);
    }
}
