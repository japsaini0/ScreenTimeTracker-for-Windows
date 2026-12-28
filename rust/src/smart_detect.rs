use std::collections::HashMap;
use std::sync::OnceLock;
use regex::Regex;

pub struct WebsiteRule {
    pattern: Regex,
    display_name: &'static str,
    category: &'static str,
}

static WEBSITE_RULES: OnceLock<Vec<WebsiteRule>> = OnceLock::new();
static BROWSER_SUFFIX_RE: OnceLock<Regex> = OnceLock::new();
static PRIVATE_TITLE_RE: OnceLock<Vec<Regex>> = OnceLock::new();
static TOR_WORD_RE: OnceLock<Regex> = OnceLock::new();

fn get_website_rules() -> &'static Vec<WebsiteRule> {
    WEBSITE_RULES.get_or_init(|| {
        let raw = vec![
            // Streaming / Entertainment
            (r"(?i)netflix", "Netflix", "Entertainment"),
            (r"(?i)disney\+|disneyplus", "Disney+", "Entertainment"),
            (r"(?i)prime video|primevideo", "Prime Video", "Entertainment"),
            (r"(?i)hotstar", "Hotstar", "Entertainment"),
            (r"(?i)hulu", "Hulu", "Entertainment"),
            (r"(?i)hbo max|hbomax", "HBO Max", "Entertainment"),
            (r"(?i)crunchyroll", "Crunchyroll", "Entertainment"),
            (r"(?i)jio ?cinema", "JioCinema", "Entertainment"),
            (r"(?i)sonyliv", "SonyLIV", "Entertainment"),
            (r"(?i)zee5", "ZEE5", "Entertainment"),
            (r"(?i)apple ?tv", "Apple TV+", "Entertainment"),
            (r"(?i)twitch\.tv|twitch", "Twitch", "Entertainment"),

            // Video
            (r"(?i)youtube\.com|youtube", "YouTube", "Entertainment"),
            (r"(?i)vimeo", "Vimeo", "Entertainment"),
            (r"(?i)dailymotion", "Dailymotion", "Entertainment"),

            // Music
            (r"(?i)spotify", "Spotify", "Music"),
            (r"(?i)soundcloud", "SoundCloud", "Music"),
            (r"(?i)apple music", "Apple Music", "Music"),
            (r"(?i)jiosaavn|saavn", "JioSaavn", "Music"),
            (r"(?i)gaana", "Gaana", "Music"),
            (r"(?i)wynk", "Wynk Music", "Music"),

            // Social
            (r"(?i)facebook|fb\.com", "Facebook", "Social"),
            (r"(?i)instagram", "Instagram", "Social"),
            (r"(?i)twitter|x\.com", "Twitter/X", "Social"),
            (r"(?i)reddit", "Reddit", "Social"),
            (r"(?i)linkedin", "LinkedIn", "Social"),
            (r"(?i)snapchat", "Snapchat", "Social"),
            (r"(?i)pinterest", "Pinterest", "Social"),
            (r"(?i)threads", "Threads", "Social"),
            (r"(?i)quora", "Quora", "Social"),

            // Communication
            (r"(?i)whatsapp", "WhatsApp", "Communication"),
            (r"(?i)telegram", "Telegram", "Communication"),
            (r"(?i)discord", "Discord", "Communication"),
            (r"(?i)slack", "Slack", "Communication"),
            (r"(?i)microsoft teams|teams", "Microsoft Teams", "Communication"),
            (r"(?i)zoom", "Zoom", "Communication"),
            (r"(?i)google meet|meet\.google", "Google Meet", "Communication"),
            (r"(?i)skype", "Skype", "Communication"),

            // Email
            (r"(?i)gmail", "Gmail", "Email"),
            (r"(?i)outlook\.(com|live|office)", "Outlook", "Email"),
            (r"(?i)yahoo ?mail", "Yahoo Mail", "Email"),
            (r"(?i)proton ?mail", "ProtonMail", "Email"),

            // Productivity
            (r"(?i)google docs|docs\.google", "Google Docs", "Productivity"),
            (r"(?i)google sheets|sheets\.google", "Google Sheets", "Productivity"),
            (r"(?i)google slides|slides\.google", "Google Slides", "Productivity"),
            (r"(?i)google drive|drive\.google", "Google Drive", "Productivity"),
            (r"(?i)notion", "Notion", "Productivity"),
            (r"(?i)trello", "Trello", "Productivity"),
            (r"(?i)asana", "Asana", "Productivity"),
            (r"(?i)jira", "Jira", "Productivity"),
            (r"(?i)figma", "Figma", "Productivity"),
            (r"(?i)canva", "Canva", "Productivity"),
            (r"(?i)overleaf", "Overleaf", "Productivity"),

            // Development
            (r"(?i)github", "GitHub", "Development"),
            (r"(?i)gitlab", "GitLab", "Development"),
            (r"(?i)stackoverflow|stack overflow", "Stack Overflow", "Development"),
            (r"(?i)codepen", "CodePen", "Development"),
            (r"(?i)replit", "Replit", "Development"),
            (r"(?i)leetcode", "LeetCode", "Development"),
            (r"(?i)hackerrank", "HackerRank", "Development"),
            (r"(?i)codeforces", "Codeforces", "Development"),
            (r"(?i)geeksforgeeks|gfg", "GeeksforGeeks", "Development"),

            // Shopping
            (r"(?i)amazon\.(com|in|co)", "Amazon", "Shopping"),
            (r"(?i)flipkart", "Flipkart", "Shopping"),

            // AI
            (r"(?i)chatgpt|openai", "ChatGPT", "AI"),
            (r"(?i)claude\.ai|anthropic", "Claude", "AI"),
            (r"(?i)gemini\.google|google gemini", "Google Gemini", "AI"),
            (r"(?i)perplexity", "Perplexity AI", "AI"),
            (r"(?i)copilot", "Copilot", "AI"),
            (r"(?i)poe\.com", "Poe", "AI"),
            (r"(?i)huggingface|hugging face", "Hugging Face", "AI"),
            (r"(?i)midjourney", "Midjourney", "AI"),
        ];

        raw.into_iter()
            .filter_map(|(pat, name, cat)| {
                Regex::new(pat).ok().map(|r| WebsiteRule {
                    pattern: r,
                    display_name: name,
                    category: cat,
                })
            })
            .collect()
    })
}

fn get_browser_suffix_re() -> &'static Regex {
    BROWSER_SUFFIX_RE.get_or_init(|| {
        Regex::new(r"(?i)\s*[-—|•]\s*(Google Chrome|Microsoft Edge|Mozilla Firefox|Brave|Opera|Vivaldi|Arc|Chromium|Safari).*$")
            .unwrap()
    })
}

pub fn is_browser(process_name: &str) -> bool {
    let p = process_name.to_lowercase();
    matches!(
        p.as_str(),
        "msedge.exe"
            | "chrome.exe"
            | "firefox.exe"
            | "brave.exe"
            | "opera.exe"
            | "vivaldi.exe"
            | "arc.exe"
            | "safari.exe"
            | "iexplore.exe"
            | "chromium.exe"
            | "comet.exe"
    )
}

fn get_private_title_patterns() -> &'static Vec<Regex> {
    PRIVATE_TITLE_RE.get_or_init(|| {
        [
            r"(?i)\bnew incognito tab\b",
            r"(?i)\byou['’]ve gone incognito\b",
            r"(?i)\bnew inprivate tab\b",
            r"(?i)\[inprivate\]",
            r"(?i)\[incognito\]",
            r"(?i)\(incognito\)\s*$",
            r"(?i)\(inprivate\)\s*$",
            r"(?i)\(private\)\s*$",
            r"(?i)\(private with tor\)\s*$",
            r"(?i)\(tor\)\s*$",
            r"(?i)\s[-—–|•]\s*incognito(\s*[-—–|•]|$)",
            r"(?i)\s[-—–|•]\s*inprivate(\s*[-—–|•]|$)",
            r"(?i)\s[-—–|•]\s*private browsing(\s*[-—–|•]|$)",
            r"(?i)\(private browsing\)\s*$",
            r"(?i)^private browsing(\s*[-—–|•]|$)",
            r"(?i)\bnew private (tab|window)\b",
            r"(?i)\bprivate window with tor\b",
            r"(?i)\bprivate browsing\s*[-—–|•]\s*mozilla firefox",
            r"(?i)\bwith tor\s*[-—–|•]\s*brave",
            r"(?i)\byou['’]re browsing privately\b",
            r"(?i)\binprivate browsing\s*$",
        ]
        .into_iter()
        .filter_map(|pat| Regex::new(pat).ok())
        .collect()
    })
}

pub fn is_private_browsing_title(process_name: &str, window_title: &str) -> bool {
    if !is_browser(process_name) {
        return false;
    }
    get_private_title_patterns()
        .iter()
        .any(|re| re.is_match(window_title))
}

pub fn is_private_avatar_label(label: &str) -> bool {
    let lower = label.to_lowercase();
    if lower.contains("incognito") || lower.contains("inprivate") || lower.contains("private") {
        return true;
    }
    TOR_WORD_RE
        .get_or_init(|| Regex::new(r"(?i)\btor\b").unwrap())
        .is_match(label)
}

pub fn detect_app(process_name: &str, window_title: &str) -> (String, String) {
    let proc_lower = process_name.to_lowercase();

    if is_browser(&proc_lower) {
        let rules = get_website_rules();
        for rule in rules {
            if rule.pattern.is_match(window_title) {
                return (rule.display_name.to_string(), rule.category.to_string());
            }
        }

        // Clean browser suffix from title
        let suffix_re = get_browser_suffix_re();
        let cleaned = suffix_re.replace(window_title, "").trim().to_string();
        if cleaned.len() > 2 && cleaned != window_title {
            let truncated = if cleaned.len() > 40 {
                format!("{}...", &cleaned[..40])
            } else {
                cleaned
            };
            return (truncated, "Browsing".to_string());
        }

        let browser_name = match proc_lower.as_str() {
            "msedge.exe" => "Microsoft Edge",
            "chrome.exe" => "Google Chrome",
            "firefox.exe" => "Firefox",
            "brave.exe" => "Brave Browser",
            "opera.exe" => "Opera",
            "vivaldi.exe" => "Vivaldi",
            "arc.exe" => "Arc Browser",
            _ => "Browser",
        };
        return (browser_name.to_string(), "Browsing".to_string());
    }

    // Known desktop apps
    let known_apps: HashMap<&str, (&str, &str)> = [
        ("code.exe", ("VS Code", "Development")),
        ("devenv.exe", ("Visual Studio", "Development")),
        ("idea64.exe", ("IntelliJ IDEA", "Development")),
        ("pycharm64.exe", ("PyCharm", "Development")),
        ("webstorm64.exe", ("WebStorm", "Development")),
        ("sublime_text.exe", ("Sublime Text", "Development")),
        ("notepad++.exe", ("Notepad++", "Development")),
        ("notepad.exe", ("Notepad", "Utilities")),
        ("windowsterminal.exe", ("Windows Terminal", "Development")),
        ("cmd.exe", ("Command Prompt", "Development")),
        ("powershell.exe", ("PowerShell", "Development")),
        ("pwsh.exe", ("PowerShell", "Development")),
        ("wt.exe", ("Windows Terminal", "Development")),
        ("antigravity.exe", ("Antigravity IDE", "Development")),

        ("explorer.exe", ("File Explorer", "System")),
        ("taskmgr.exe", ("Task Manager", "System")),
        ("systemsettings.exe", ("Settings", "System")),
        ("control.exe", ("Control Panel", "System")),

        ("winword.exe", ("Microsoft Word", "Productivity")),
        ("excel.exe", ("Microsoft Excel", "Productivity")),
        ("powerpnt.exe", ("Microsoft PowerPoint", "Productivity")),
        ("onenote.exe", ("OneNote", "Productivity")),
        ("outlook.exe", ("Outlook", "Email")),

        ("spotify.exe", ("Spotify", "Music")),
        ("discord.exe", ("Discord", "Communication")),
        ("slack.exe", ("Slack", "Communication")),
        ("teams.exe", ("Microsoft Teams", "Communication")),
        ("ms-teams.exe", ("Microsoft Teams", "Communication")),
        ("telegram.exe", ("Telegram", "Communication")),
        ("whatsapp.exe", ("WhatsApp", "Communication")),
        ("zoom.exe", ("Zoom", "Communication")),
        ("skype.exe", ("Skype", "Communication")),

        ("vlc.exe", ("VLC Media Player", "Entertainment")),
        ("mpv.exe", ("mpv", "Entertainment")),
        ("photoshop.exe", ("Photoshop", "Creative")),
        ("blender.exe", ("Blender", "Creative")),
        ("steam.exe", ("Steam", "Gaming")),
        ("epicgameslauncher.exe", ("Epic Games", "Gaming")),
    ].into_iter().collect();

    if let Some(&(name, cat)) = known_apps.get(proc_lower.as_str()) {
        return (name.to_string(), cat.to_string());
    }

    // Fallback: Clean executable name
    let clean_name = process_name
        .trim_end_matches(".exe")
        .trim_end_matches(".EXE")
        .replace('_', " ")
        .replace('-', " ");

    let words: Vec<String> = clean_name
        .split_whitespace()
        .map(|w| {
            let mut c = w.chars();
            match c.next() {
                None => String::new(),
                Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
            }
        })
        .collect();

    let display = if words.is_empty() {
        "Unknown".to_string()
    } else {
        words.join(" ")
    };

    (display, "Other".to_string())
}

pub fn get_category_color(category: &str) -> &'static str {
    match category {
        "Entertainment" => "#E74C3C",
        "Music" => "#9B59B6",
        "Social" => "#E91E63",
        "Communication" => "#3498DB",
        "Email" => "#1ABC9C",
        "Productivity" => "#2ECC71",
        "Development" => "#F39C12",
        "Browsing" => "#95A5A6",
        "Shopping" => "#FF9800",
        "Education" => "#00BCD4",
        "AI" => "#7C4DFF",
        "News" => "#607D8B",
        "Gaming" => "#FF5722",
        "Creative" => "#E040FB",
        "System" => "#78909C",
        "Utilities" => "#90A4AE",
        _ => "#546E7A",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_private_browser_titles_without_false_positives() {
        assert!(is_private_browsing_title(
            "chrome.exe",
            "New Incognito Tab - Google Chrome"
        ));
        assert!(is_private_browsing_title(
            "chrome.exe",
            "New Incognito Tab - Chromium"
        ));
        assert!(is_private_browsing_title(
            "chrome.exe",
            "Example - Google Chrome (Incognito)"
        ));
        assert!(is_private_browsing_title(
            "msedge.exe",
            "about:blank - [InPrivate] - Microsoft\u{200b} Edge Beta"
        ));
        assert!(is_private_browsing_title(
            "msedge.exe",
            "New InPrivate tab - Personal - Microsoft Edge"
        ));
        assert!(is_private_browsing_title(
            "firefox.exe",
            "Example — Private Browsing"
        ));
        assert!(is_private_browsing_title(
            "firefox.exe",
            "Mozilla Firefox — Private Browsing"
        ));
        assert!(is_private_browsing_title(
            "brave.exe",
            "New Private Tab - Brave"
        ));
        assert!(is_private_browsing_title(
            "brave.exe",
            "Private Window with Tor - Brave"
        ));

        assert!(is_private_browsing_title(
            "brave.exe",
            "TestSite - Brave (Private)"
        ));
        assert!(is_private_browsing_title(
            "msedge.exe",
            "TestSite - Microsoft Edge Beta (InPrivate)"
        ));
        assert!(is_private_browsing_title(
            "comet.exe",
            "New Incognito Tab - Comet"
        ));

        // Normal browser pages mentioning incognito/private in page title should not trigger title check.
        assert!(!is_private_browsing_title(
            "chrome.exe",
            "Incognito - Google Chrome"
        ));
        assert!(!is_private_browsing_title(
            "chrome.exe",
            "Diary (Private) - Google Chrome"
        ));
        assert!(!is_private_browsing_title(
            "chrome.exe",
            "What is Private Browsing? - Wikipedia - Google Chrome"
        ));
        assert!(!is_private_browsing_title(
            "msedge.exe",
            "How InPrivate mode works - Microsoft Edge"
        ));
        // Non-browser apps should never trigger browser private detection.
        assert!(!is_private_browsing_title(
            "code.exe",
            "New Incognito Tab - Visual Studio Code"
        ));
    }

    #[test]
    fn detects_private_avatar_button_labels() {
        assert!(is_private_avatar_label("Incognito"));
        assert!(is_private_avatar_label("InPrivate browsing"));
        assert!(is_private_avatar_label("You're Private"));
        assert!(is_private_avatar_label("Private"));
        assert!(is_private_avatar_label("Private with Tor"));
        assert!(is_private_avatar_label("Tor"));

        assert!(!is_private_avatar_label("Sign in to Chrome?"));
        assert!(!is_private_avatar_label("Profile 1"));
        assert!(!is_private_avatar_label("You"));
        assert!(!is_private_avatar_label("Victor"));
        assert!(!is_private_avatar_label("Editor"));
    }
}
