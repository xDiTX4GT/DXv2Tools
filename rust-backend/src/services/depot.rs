use reqwest::{Client, Response};

use crate::config::MANIFESTHUB2_DEPOT_API;

pub async fn open(
    client: &Client,
    api_key: &str,
    depot_id: i128,
    manifest_id: i128,
) -> Result<Response, reqwest::Error> {
    let url = MANIFESTHUB2_DEPOT_API
        .replace("{depot_id}", &depot_id.to_string())
        .replace("{manifest_id}", &manifest_id.to_string())
        .replace("{manifesthub2_depot_apikey}", api_key);

    client.get(url).send().await
}
