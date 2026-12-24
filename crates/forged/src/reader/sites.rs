//! The sites you listed in the extension, and the ones among them where you
//! let bots click and type (ADR 43). It's you who keeps both, in Chrome.

use forge_core::browser::PageUrl;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Sites {
    listed: Vec<String>,
    /// None from an extension that can't act.
    switched_on: Option<Vec<String>>,
}

impl Sites {
    pub fn new(listed: Vec<String>, switched_on: Option<Vec<String>>) -> Self {
        Self {
            listed,
            switched_on,
        }
    }

    pub fn listed(&self) -> &[String] {
        &self.listed
    }

    /// The listed sites you switched on.
    pub fn switched_on(&self) -> Vec<String> {
        let on = |site: &&String| self.is_switched_on(site);
        self.listed.iter().filter(on).cloned().collect()
    }

    /// Whether the extension can take steps at all.
    pub(super) fn can_act(&self) -> bool {
        self.switched_on.is_some()
    }

    /// The listed site `url` is on. Of two, the nearer one: what you said of
    /// `mail.example.com` counts there, not what you said of `example.com`.
    pub(super) fn of(&self, url: &PageUrl) -> Option<&str> {
        let on = self.listed.iter().filter(|site| url.is_on(site));
        on.max_by_key(|site| site.len()).map(String::as_str)
    }

    /// Whether bots may click and type on the site `url` is on.
    pub fn may_act(&self, url: &PageUrl) -> bool {
        self.of(url).is_some_and(|site| self.is_switched_on(site))
    }

    fn is_switched_on(&self, site: &str) -> bool {
        let mut on = self.switched_on.iter().flatten();
        on.any(|switched| switched == site)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sites(listed: &[&str], on: &[&str]) -> Sites {
        let owned = |names: &[&str]| names.iter().map(ToString::to_string).collect();
        Sites::new(owned(listed), Some(owned(on)))
    }

    fn may_act(sites: &Sites, url: &str) -> bool {
        sites.may_act(&PageUrl::parse(url).unwrap())
    }

    #[test]
    fn bots_act_only_where_you_switched_it_on() {
        let sites = sites(&["example.com", "example.org"], &["example.com"]);
        assert!(may_act(&sites, "https://example.com/a"));
        assert!(may_act(&sites, "https://www.example.com/a"));
        for other in [
            "https://example.org/",
            "https://notexample.com/",
            "https://example.com.bank.test/",
            "https://bank.test/example.com",
        ] {
            assert!(!may_act(&sites, other), "{other}");
        }
    }

    #[test]
    fn what_you_said_of_the_nearer_site_counts() {
        let kept = sites(&["example.com", "mail.example.com"], &["example.com"]);
        assert!(may_act(&kept, "https://example.com/"));
        assert!(!may_act(&kept, "https://mail.example.com/"));
        assert!(!may_act(&kept, "https://a.mail.example.com/"));
        let other = sites(&["example.com", "mail.example.com"], &["mail.example.com"]);
        assert!(may_act(&other, "https://mail.example.com/"));
        assert!(!may_act(&other, "https://example.com/"));
    }

    #[test]
    fn a_site_switched_on_but_not_listed_is_no_site() {
        let sites = sites(&["example.org"], &["example.com"]);
        assert!(!may_act(&sites, "https://example.com/"));
        assert!(sites.switched_on().is_empty());
        let before = Sites::new(vec!["example.com".into()], None);
        assert!(!may_act(&before, "https://example.com/") && !before.can_act());
    }
}
