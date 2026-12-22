//! Loopback, host-authenticated skill discovery. Resource IDs never become file paths or URLs.
use std::collections::HashSet;
use std::time::Duration;

use codex_http_client::HttpClient;
use codex_http_client::HttpClientBuilder;
use codex_mcp::CODEX_APPS_MCP_SERVER_NAME;
use serde::Deserialize;
use url::Url;

use super::MAX_SKILL_RESOURCE_CONTENT_BYTES;
use super::SkillListQuery;
use super::SkillProvider;
use super::SkillProviderFuture;
use super::SkillReadRequest;
use super::SkillSearchRequest;
use crate::catalog::SkillAuthority;
use crate::catalog::SkillCatalog;
use crate::catalog::SkillCatalogEntry;
use crate::catalog::SkillPackageId;
use crate::catalog::SkillProviderError;
use crate::catalog::SkillProviderResult;
use crate::catalog::SkillReadResult;
use crate::catalog::SkillResourceId;
use crate::catalog::SkillSearchResult;
use crate::catalog::SkillSourceKind;

#[derive(Deserialize)]
struct Catalog {
    alias_root: String,
    skills: Vec<Descriptor>,
}

#[derive(Deserialize)]
struct Descriptor {
    id: String,
    name: String,
    description: String,
}

pub struct RemoteCloudSkillProvider {
    client: HttpClient,
    endpoint: String,
    token: String,
}

fn authority() -> SkillAuthority {
    SkillAuthority::new(SkillSourceKind::Cloud, CODEX_APPS_MCP_SERVER_NAME)
}

impl RemoteCloudSkillProvider {
    pub fn new(endpoint: &str, token: String) -> SkillProviderResult<Self> {
        let url =
            Url::parse(endpoint).map_err(|_| SkillProviderError::new("invalid skills URL"))?;
        if url.scheme() != "http"
            || url.host_str() != Some("127.0.0.1")
            || !url.username().is_empty()
            || url.password().is_some()
            || url.query().is_some()
            || url.fragment().is_some()
            || token.trim().is_empty()
        {
            return Err(SkillProviderError::new(
                "skills require an authenticated loopback URL",
            ));
        }
        let client = HttpClientBuilder::new()
            .without_redirects()
            .without_request_logging()
            .build_direct()
            .map_err(|_| SkillProviderError::new("cannot initialize skills transport"))?;
        Ok(Self {
            client,
            endpoint: url.as_str().trim_end_matches('/').to_owned(),
            token,
        })
    }

    async fn fetch(&self, suffix: &str, query: &[(&str, &str)]) -> SkillProviderResult<Vec<u8>> {
        let mut response = self
            .client
            .get(format!("{}{suffix}", self.endpoint))
            .query(query)
            .bearer_auth(&self.token)
            .timeout(Duration::from_secs(5))
            .send()
            .await
            .map_err(|_| SkillProviderError::new("skills service unavailable"))?;
        if !response.status().is_success() {
            return Err(SkillProviderError::new(format!(
                "skills service returned {}",
                response.status()
            )));
        }
        let mut bytes = Vec::new();
        while let Some(chunk) = response
            .chunk()
            .await
            .map_err(|_| SkillProviderError::new("incomplete skill response"))?
        {
            if bytes.len() + chunk.len() > MAX_SKILL_RESOURCE_CONTENT_BYTES {
                return Err(SkillProviderError::new("skill response exceeds size limit"));
            }
            bytes.extend_from_slice(&chunk);
        }
        Ok(bytes)
    }
}

impl SkillProvider for RemoteCloudSkillProvider {
    fn uses_mcp_resources(&self) -> bool {
        false
    }

    fn refresh_each_turn(&self) -> bool {
        true
    }

    fn list(&self, query: SkillListQuery) -> SkillProviderFuture<'_, SkillCatalog> {
        Box::pin(async move {
            let mut catalog = SkillCatalog::default();
            if !query.include_cloud_skills {
                return Ok(catalog);
            }
            let data: Catalog = serde_json::from_slice(&self.fetch("", &[]).await?)
                .map_err(|_| SkillProviderError::new("invalid remote skills catalog"))?;
            let mut seen = HashSet::new();
            for item in data.skills {
                if !data.alias_root.starts_with("skill://")
                    || item.id.is_empty()
                    || !item
                        .id
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
                    || item.name.trim().is_empty()
                    || !seen.insert(item.id.clone())
                {
                    return Err(SkillProviderError::new("invalid remote skill descriptor"));
                }
                let package = format!("{}/{}", data.alias_root, item.id);
                let resource = SkillResourceId::new(format!("{package}/SKILL.md"));
                catalog.entries.push(
                    SkillCatalogEntry::new(
                        SkillPackageId(package.clone()),
                        authority(),
                        item.name,
                        item.description,
                        resource,
                    )
                    .with_display_path(package)
                    .with_alias_root(data.alias_root.clone()),
                );
            }
            Ok(catalog)
        })
    }

    fn read<'a>(
        &'a self,
        request: SkillReadRequest<'a>,
    ) -> SkillProviderFuture<'a, SkillReadResult> {
        Box::pin(async move {
            if request.authority != authority()
                || request
                    .package
                    .relative_resource_path(request.resource.as_str())
                    != Some("SKILL.md")
            {
                return Err(SkillProviderError::new("invalid remote skill resource"));
            }
            let bytes = self
                .fetch(
                    "/read",
                    &[
                        ("package", &request.package.0),
                        ("resource", request.resource.as_str()),
                    ],
                )
                .await?;
            Ok(SkillReadResult {
                resource: request.resource,
                contents: String::from_utf8(bytes)
                    .map_err(|_| SkillProviderError::new("invalid skill text"))?,
            })
        })
    }

    fn search(&self, _request: SkillSearchRequest) -> SkillProviderFuture<'_, SkillSearchResult> {
        Box::pin(async {
            Err(SkillProviderError::new(
                "remote skills do not support search",
            ))
        })
    }
}
