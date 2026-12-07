import Foundation

// MARK: - Brand links
// Every link to Manly Beach Labs and to this project is built by `utmURL` below, so the tag convention lives in one place (D-041,
// the same convention as Calendar Desk's).
//
//   utm_source   always "colima-desk"
//   utm_medium   app
//   utm_campaign about | help
//   utm_content  website | x | github | whats_new
//
// The tags only travel inside a link the person clicks. The app sends nothing by itself. Colima's and Lima's links carry no tags.
//
// CastleDesign has its own `Brand` (the accent colour): a file that imports both modules names this one `DeskKit.Brand`.

/// The maker and the project, in one place (the About page and the Help menu read them).
public enum Brand {
    public static let name = "Manly Beach Labs"
    public static let website = "https://manlybeachlabs.com"
    public static let x = "https://x.com/manlybeachlabs"
    public static let repo = "https://github.com/manlybeachlabs/colima-desk"
    /// The app's own site (the landing page).
    public static let appWebsite = "https://colima-desk.github.io/"
    /// The maker's GitHub (its other free apps).
    public static let org = "https://github.com/manlybeachlabs"
    public static let license = "MIT"

    /// The Info.plist key a test build may set to send the project's links somewhere else (`DESK_PROJECT_URL` in Scripts/build-app.sh).
    public static let projectOverrideKey = "DeskProjectURL"

    /// The override from an Info.plist dictionary; nil when missing, empty or not an http(s) URL.
    public static func projectOverride(info: [String: Any]?) -> URL? {
        guard let text = (info?[projectOverrideKey] as? String)?.trimmingCharacters(in: .whitespaces), !text.isEmpty,
              let url = URL(string: text), url.scheme == "https" || url.scheme == "http" else { return nil }
        return url
    }
}

/// The tag values the convention allows.
public enum UTM {
    public static let source = "colima-desk"
    public static let mediums: Set<String> = ["app"]
    public static let campaigns: Set<String> = ["about", "help"]
    public static let contents: Set<String> = ["website", "x", "github", "whats_new"]
}

/// `base` plus the four utm_ tags of the convention (existing query items are kept). A bare host gets the path "/".
public func utmURL(_ base: String, medium: String, campaign: String, content: String) -> URL {
    guard var c = URLComponents(string: base) else { return URL(string: base) ?? URL(string: Brand.website)! }
    if c.path.isEmpty { c.path = "/" }
    c.queryItems = (c.queryItems ?? []) + [
        URLQueryItem(name: "utm_source", value: UTM.source),
        URLQueryItem(name: "utm_medium", value: medium),
        URLQueryItem(name: "utm_campaign", value: campaign),
        URLQueryItem(name: "utm_content", value: content),
    ]
    return c.url ?? URL(string: base)!
}

/// Tooltip text for a link: host and path only, no query (the utm_ tags are not for people to read).
public func linkTooltip(_ url: URL) -> String {
    guard var c = URLComponents(url: url, resolvingAgainstBaseURL: false) else { return url.absoluteString }
    c.query = nil; c.fragment = nil
    return (c.host ?? "") + c.path
}

/// A link the app shows, with the placement that names it.
public struct BrandLink: Equatable, Sendable {
    public let id: String
    public let url: URL
    public init(id: String, url: URL) { self.id = id; self.url = url }

    /// True when the tags are exactly the convention above.
    public var followsConvention: Bool {
        let q = Dictionary((URLComponents(url: url, resolvingAgainstBaseURL: false)?.queryItems ?? []).map { ($0.name, $0.value ?? "") },
                           uniquingKeysWith: { a, _ in a })
        return q["utm_source"] == UTM.source && UTM.mediums.contains(q["utm_medium"] ?? "")
            && UTM.campaigns.contains(q["utm_campaign"] ?? "") && UTM.contents.contains(q["utm_content"] ?? "")
    }
}

/// Every brand link of the app.
public enum BrandLinks {
    public static func about(_ base: String, content: String) -> URL { utmURL(base, medium: "app", campaign: "about", content: content) }
    public static var aboutWebsite: URL { about(Brand.website, content: "website") }
    public static var aboutX: URL { about(Brand.x, content: "x") }
    public static var aboutGitHub: URL { about(Brand.repo, content: "github") }
    /// Made by Manly Beach Labs' GitHub button: the maker's page (the project's source is About's first part, `aboutGitHub`).
    public static var aboutMakerGitHub: URL { about(Brand.org, content: "github") }
    public static var aboutWhatsNew: URL { about(Brand.repo + "/releases", content: "whats_new") }
    /// About's first part (the app itself, owner review 3): its site, its licence text and a new issue.
    public static var aboutAppWebsite: URL { about(Brand.appWebsite, content: "website") }
    public static var aboutLicence: URL { about(Brand.repo + "/blob/main/LICENSE", content: "github") }
    public static var aboutReportProblem: URL { about(Brand.repo + "/issues/new?labels=bug", content: "github") }

    /// The Help menu's project links: the repo (or a test build's override), its new-issue form with a label.
    public static func help(project: URL? = nil) -> URL { helpLink(project, path: nil, label: nil) }
    public static func helpIssue(label: String, project: URL? = nil) -> URL { helpLink(project, path: "issues/new", label: label) }

    private static func helpLink(_ project: URL?, path: String?, label: String?) -> URL {
        var base = project ?? URL(string: Brand.repo)!
        if let path { base = base.appending(path: path) }
        if let label { base = base.appending(queryItems: [URLQueryItem(name: "labels", value: label)]) }
        return utmURL(base.absoluteString, medium: "app", campaign: "help", content: "github")
    }

    /// Every brand link of the app, in a stable order (compared with a golden list in the tests).
    public static var all: [BrandLink] { [
        BrandLink(id: "about.website", url: aboutWebsite),
        BrandLink(id: "about.x", url: aboutX),
        BrandLink(id: "about.github", url: aboutGitHub),
        BrandLink(id: "about.whats-new", url: aboutWhatsNew),
        BrandLink(id: "about.app-website", url: aboutAppWebsite),
        BrandLink(id: "about.licence", url: aboutLicence),
        BrandLink(id: "about.report-problem", url: aboutReportProblem),
        BrandLink(id: "about.maker-github", url: aboutMakerGitHub),
        BrandLink(id: "help.help", url: help()),
        BrandLink(id: "help.report-bug", url: helpIssue(label: "bug")),
        BrandLink(id: "help.request-feature", url: helpIssue(label: "enhancement")),
    ] }
}

/// Colima's and Lima's pages: no tags (they are not ours).
public enum ColimaLinks {
    public static let github = URL(string: "https://github.com/abiosoft/colima")!
    public static let docs = URL(string: "https://colima.run/docs/")!
    public static let lima = URL(string: "https://lima-vm.io")!
}
