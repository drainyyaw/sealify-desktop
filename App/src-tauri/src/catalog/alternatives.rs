use super::{
    providers::{endpoint, text},
    *,
};

fn words(value: &str) -> String {
    value
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

impl Catalog {
    async fn archive_release(
        &self,
        client: &SearchClient,
        artist: &str,
        album: &str,
    ) -> Result<Vec<Record>, String> {
        let name = words(artist);
        let title = words(album);
        if name.is_empty() || title.is_empty() {
            return Err(INVALID.into());
        }
        let q = format!(
            "mediatype:audio AND creator:(\"{name}\") AND title:(\"{title}\") AND licenseurl:*"
        );
        let url = endpoint(
            "https://archive.org/advancedsearch.php",
            &[
                ("q", &q),
                ("fl[]", "identifier"),
                ("fl[]", "licenseurl"),
                ("rows", "8"),
                ("output", "json"),
            ],
        );
        let data = self.json(client, Provider::Archive, url).await?;
        let docs = data["response"]["docs"].as_array().ok_or(BAD_RESPONSE)?;
        let ids: Vec<String> = docs
            .iter()
            .filter(|doc| {
                text(&doc["licenseurl"])
                    .is_some_and(|url| license(&url.replacen("http://", "https://", 1)))
            })
            .filter_map(|doc| text(&doc["identifier"]).map(str::to_owned))
            .take(3)
            .collect();
        let mut jobs = stream::iter(ids)
            .map(|id: String| async move { self.archive_item(client, &id).await })
            .buffered(2);
        let mut rows = Vec::new();
        let mut error = None;
        while let Some(result) = jobs.next().await {
            match result {
                Ok(items) => rows.extend(items),
                Err(e) => error = Some(e),
            }
        }
        if rows.is_empty()
            && let Some(error) = error
        {
            return Err(error);
        }
        Ok(rows)
    }

    async fn alternatives(
        &self,
        client: &SearchClient,
        source: Provider,
        artist: &str,
        album: &str,
    ) -> Result<Vec<Record>, String> {
        if [artist, album]
            .iter()
            .any(|value| value.trim().is_empty() || value.chars().count() > 250)
        {
            return Err(INVALID.into());
        }
        let rows = match source {
            Provider::Archive => self.archive_release(client, artist, album).await?,
            Provider::Hearthis
            | Provider::Audius
            | Provider::Jamendo
            | Provider::Openverse
            | Provider::Ccmixter => {
                let term = format!("{artist} {album}");
                self.fetch(client, source, &term, None).await?
            }
            _ => return Err(INVALID.into()),
        };
        let mut seen = std::collections::HashSet::new();
        let rows: Vec<_> = rows
            .into_iter()
            .filter(|row| {
                row.stream.is_some() && row.duration_ms.is_some() && seen.insert(row.url.clone())
            })
            .take(100)
            .collect();
        self.remember(&rows);
        Ok(rows)
    }
}

#[tauri::command]
pub async fn verify_recording(
    client: State<'_, SearchClient>,
    catalog: State<'_, Catalog>,
    url: String,
) -> Result<bool, String> {
    let record = catalog.cached(&url).ok_or(MISSING)?;
    let stream = record.stream.as_deref().ok_or(MISSING)?;
    Ok(crate::network::supports_ranges(client.http()?, stream).await)
}

#[tauri::command]
pub async fn release_candidates(
    client: State<'_, SearchClient>,
    catalog: State<'_, Catalog>,
    source: Provider,
    artist: String,
    album: String,
) -> Result<Vec<Record>, String> {
    tokio::time::timeout(
        Duration::from_secs(9),
        catalog.alternatives(&client, source, artist.trim(), album.trim()),
    )
    .await
    .map_err(|_| OFFLINE)?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fixed_archive_fields_only() {
        assert_eq!(words(" Si\" OR creator:* (Ты) "), "Si OR creator Ты");
        assert!(words(".../?").is_empty());
    }

    #[test]
    #[ignore = "Internet Archive public release and range check"]
    fn live_release_candidates() {
        tauri::async_runtime::block_on(async {
            let client = SearchClient::default();
            let catalog = Catalog::default();
            let rows = catalog
                .alternatives(&client, Provider::Archive, "bleood", "rascal 51")
                .await
                .unwrap();
            let track = rows.iter().find(|r| r.title == "bpd").unwrap();
            assert!(track.catalog.license.is_some());
            assert!(
                crate::network::supports_ranges(
                    client.http().unwrap(),
                    track.stream.as_deref().unwrap()
                )
                .await
            );
            println!(
                "Internet Archive: {} candidates for rascal 51, bpd range confirmed",
                rows.len()
            );
        });
    }
}
