use crate::{extractors::permissions::Member, permissions::Permission, response::ApiResponse};
use serde::Serialize;

#[derive(Serialize)]
pub struct Guide {
    topic: &'static str,
    slug: &'static str,
    keywords: &'static str,
    markdown: &'static str,
}

macro_rules! guide {
    ($topic:literal, $slug:literal, $keywords:literal) => {
        Guide {
            topic: $topic,
            slug: $slug,
            keywords: $keywords,
            markdown: include_str!(concat!("../../../../docs/help/", $slug, ".md")),
        }
    };
}

pub async fn list_help_guides(Member(actor): Member) -> ApiResponse<Vec<Guide>> {
    let mut articles = vec![
        guide!(
            "Getting started",
            "first-steps",
            "find missing empty personal dashboard basics"
        ),
        guide!(
            "Getting started",
            "access",
            "hidden missing button tab disabled denied permissions"
        ),
        guide!(
            "Getting started",
            "account",
            "login log in cant sign in recovery logout devices verification reset"
        ),
        guide!(
            "Instances",
            "power",
            "reboot shutdown stopped server offline frozen CPU RAM memory stats metrics"
        ),
        guide!(
            "Instances",
            "applications",
            "process launch startup environment primary app"
        ),
        guide!(
            "Instances",
            "console",
            "shell commands stdout output logs agent"
        ),
        guide!(
            "Instances",
            "files",
            "file manager upload download directory archive permissions"
        ),
        guide!(
            "Networking",
            "addresses",
            "ip allocation hostname copy public private ports"
        ),
        guide!(
            "Networking",
            "connection",
            "cannot connect refused unreachable timeout timed out localhost"
        ),
        guide!(
            "Workspaces",
            "sharing",
            "invite team members join accept transfer move ownership"
        ),
        guide!(
            "Workspaces",
            "overrides",
            "permissions access read only deny allow inherit"
        ),
    ];

    // Keep restricted text out of the browser bundle and the search index for regular accounts.
    if actor.access.effective.contains(Permission::AdminAccess) {
        articles.extend([
            guide!(
                "Infrastructure",
                "vnodes",
                "location host health report disk storage maintenance api key"
            ),
            guide!(
                "Infrastructure",
                "networks",
                "bridges DHCP IP pools interfaces IPv6 IPv4 NAT"
            ),
            guide!(
                "Infrastructure",
                "allocations",
                "publish forward public IP aliases port pools DNAT"
            ),
            guide!(
                "Deployment",
                "create-instance",
                "provision import container VM limits ownership"
            ),
            guide!(
                "Deployment",
                "blueprints",
                "vbp package editor manifest toml installer variables"
            ),
            guide!(
                "Deployment",
                "provisioning",
                "install failed reinstall repair retry"
            ),
            guide!(
                "Administration",
                "users",
                "create disable enable delete password setup"
            ),
            guide!(
                "Administration",
                "roles",
                "hierarchy admin access default everyone permissions"
            ),
            guide!(
                "Administration",
                "panel-config",
                "registration panel name presets appearance layout themes vpt css assets import preview editor create build colors recovery desktop cloud studio audit logs resend api key sender email frontend url origin smtp tls starttls relay authentication provider"
            ),
        ]);
    }

    ApiResponse::ok(articles)
}
