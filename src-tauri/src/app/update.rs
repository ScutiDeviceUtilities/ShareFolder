use std::time::Duration;

use serde::{Deserialize, Serialize};

const NEWEST: &str = "https://api.github.com/repos/ScutiDeviceUtilities/ShareFolder/releases/latest";
pub const RELEASE_PAGE: &str = "https://github.com/ScutiDeviceUtilities/ShareFolder/releases/latest";

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Update {
    current: String,
    newest: String,
    is_new: bool,
}

#[derive(Deserialize)]
struct Release {
    tag_name: String,
}

pub async fn check(current: String) -> Result<Update, String> {
    let newest = newest().await.map_err(|error| match error.status() {
        Some(status) => format!("GitHub answered with error {}.", status.as_u16()),
        None => "GitHub could not be reached.".to_string(),
    })?;
    let is_new = numbers(&newest) > numbers(&current);
    Ok(Update { current, newest: newest.trim_start_matches('v').into(), is_new })
}

async fn newest() -> reqwest::Result<String> {
    let client = reqwest::Client::builder().user_agent("update-check").timeout(Duration::from_secs(15)).build()?;
    let release: Release = client.get(NEWEST).send().await?.error_for_status()?.json().await?;
    Ok(release.tag_name)
}

fn numbers(version: &str) -> Vec<u32> {
    version.trim_start_matches('v').split('.').map(|part| part.parse().unwrap_or(0)).collect()
}

#[cfg(test)]
mod tests {
    use super::numbers;

    #[test]
    fn versions_compare_as_numbers() {
        assert!(numbers("v1.10.0") > numbers("1.9.0"));
        assert!(numbers("1.0.0") <= numbers("1.0.0"));
    }
}
