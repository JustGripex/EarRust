//! Parsing of icon resource specs such as `%SystemRoot%\system32\mmres.dll,-3010`.

/// A parsed icon location: a file and which of its icons to use.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IconSpec {
    /// File path with environment variables expanded.
    pub path: String,
    /// Negative: resource id. Non-negative: zero-based index.
    pub index: i32,
}

impl IconSpec {
    /// Parses `path[,index]`.
    ///
    /// Accepts a leading `@`, quotes around the path or around everything, and
    /// commas inside the path (only a number after the last comma counts as an
    /// index). A symbolic id like `,-IDI_ICON1`, which some players write even
    /// though Windows cannot resolve it, is dropped and means the first icon.
    /// `None` when no path is left.
    pub fn parse(spec: &str) -> Option<Self> {
        let spec = spec.trim();
        let spec = spec.strip_prefix('@').unwrap_or(spec).trim();

        let (path, index) = match spec.strip_prefix('"').and_then(|rest| rest.split_once('"')) {
            Some((quoted, rest)) => match rest.trim().strip_prefix(',') {
                Some(index) => (quoted, index.trim().parse().unwrap_or(0)),
                None => split_index(quoted),
            },
            None => split_index(spec),
        };

        let path = expand_env_vars(path.trim().trim_matches('"'), |name| std::env::var(name).ok());
        (!path.is_empty() && !path.contains('\0')).then_some(Self { path, index })
    }
}

/// Splits `path,index` at the last comma if what follows really is an index.
fn split_index(text: &str) -> (&str, i32) {
    let Some((path, tail)) = text.rsplit_once(',') else {
        return (text, 0);
    };
    let tail = tail.trim();
    match tail.parse() {
        Ok(index) => (path, index),
        Err(_) if tail.starts_with('-') || tail.is_empty() => (path, 0),
        Err(_) => (text, 0),
    }
}

/// Replaces every `%NAME%` that `lookup` knows; unknown names stay as they are,
/// like `ExpandEnvironmentStrings` does.
pub fn expand_env_vars(text: &str, lookup: impl Fn(&str) -> Option<String>) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some((before, after)) = rest.split_once('%') {
        out.push_str(before);
        let value = after
            .split_once('%')
            .filter(|(name, _)| !name.is_empty() && !name.contains(['=', '\0']))
            .and_then(|(name, tail)| Some((lookup(name)?, tail)));
        match value {
            Some((value, tail)) => {
                out.push_str(&value);
                rest = tail;
            }
            None => {
                out.push('%');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(spec: &str) -> (String, i32) {
        let spec = IconSpec::parse(spec).expect("spec should parse");
        (spec.path, spec.index)
    }

    fn at(path: &str, index: i32) -> (String, i32) {
        (path.to_owned(), index)
    }

    #[test]
    fn negative_id_and_index() {
        assert_eq!(parse(r"C:\x\y.dll,-3010"), at(r"C:\x\y.dll", -3010));
        assert_eq!(parse(r"C:\x\y.dll,2"), at(r"C:\x\y.dll", 2));
        assert_eq!(parse(r"C:\x\y.dll, -5 "), at(r"C:\x\y.dll", -5));
        assert_eq!(parse(r"C:\x\y.dll"), at(r"C:\x\y.dll", 0));
        assert_eq!(parse(r"@C:\x\y.dll,-7"), at(r"C:\x\y.dll", -7));
    }

    #[test]
    fn quoted_paths() {
        assert_eq!(parse(r#""C:\a b\y.dll",-5"#), at(r"C:\a b\y.dll", -5));
        assert_eq!(parse(r#""C:\a b\y.dll,-5""#), at(r"C:\a b\y.dll", -5));
        assert_eq!(parse(r#""C:\a,1\y.dll",3"#), at(r"C:\a,1\y.dll", 3));
        assert_eq!(parse(r#""C:\a b\y.exe""#), at(r"C:\a b\y.exe", 0));
        assert_eq!(parse(r#""C:\unterminated.exe"#), at(r"C:\unterminated.exe", 0));
    }

    #[test]
    fn commas_in_the_path() {
        assert_eq!(parse(r"C:\Foo, Inc\app.exe"), at(r"C:\Foo, Inc\app.exe", 0));
        assert_eq!(parse(r"C:\Foo, Inc\app.exe,-12"), at(r"C:\Foo, Inc\app.exe", -12));
    }

    #[test]
    fn symbolic_or_missing_id_means_the_first_icon() {
        assert_eq!(parse(r"C:\Plex\Plex.exe,-IDI_ICON1"), at(r"C:\Plex\Plex.exe", 0));
        assert_eq!(parse(r"C:\Plex\Plex.exe,"), at(r"C:\Plex\Plex.exe", 0));
    }

    #[test]
    fn empty_specs() {
        for spec in ["", "  ", "@", ",", ",-1", "\"\"", "\"\",3"] {
            assert_eq!(IconSpec::parse(spec), None, "{spec:?}");
        }
    }

    #[test]
    fn env_vars_in_a_spec() {
        let root = std::env::var("SystemRoot").expect("SystemRoot is always set on Windows");
        assert_eq!(parse(r"%systemroot%\system32\mmres.dll,-3010"), (format!(r"{root}\system32\mmres.dll"), -3010));
    }

    #[test]
    fn env_expansion() {
        let lookup = |name: &str| (name == "A").then(|| "1".to_owned());
        assert_eq!(expand_env_vars("%A%x%A%", lookup), "1x1");
        assert_eq!(expand_env_vars("%B%%A%", lookup), "%B%1");
        assert_eq!(expand_env_vars("100%", lookup), "100%");
        assert_eq!(expand_env_vars("%%A%", lookup), "%1");
        assert_eq!(expand_env_vars("", lookup), "");
    }
}
