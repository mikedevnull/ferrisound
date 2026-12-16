//! Reading responses of servers that aren't trusted to be reasonable.

/// Largest image file to download, whatever its dimensions.
pub const MAX_IMAGE_BYTES: usize = 20 * 1024 * 1024;

/// The whole body, or `None` if it is larger than `max` bytes. Stops reading
/// as soon as that is clear.
pub async fn read_limited(
    mut response: reqwest::Response,
    max: usize,
) -> reqwest::Result<Option<Vec<u8>>> {
    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await? {
        if body.len() + chunk.len() > max {
            return Ok(None);
        }
        body.extend_from_slice(&chunk);
    }
    Ok(Some(body))
}
