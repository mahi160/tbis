use anyhow::Result;
use gpui_kit::http_client::{AsyncBody, Request};

use super::Api;
use super::types::{Item, Kind, Person, PlaybackItem, TrickplayInfo};
use crate::body::read_limited;

/// One artwork, scrub tile or subtitle file: far above any real one.
const MAX_ASSET: u64 = 32 << 20;

impl Api {
    /// One sprite-sheet tile (a grid of `info.tile_width`x`info.tile_height` thumbnails).
    pub fn trickplay_tile_url(
        &self,
        item: &PlaybackItem,
        info: &TrickplayInfo,
        tile: i32,
    ) -> String {
        // trickplay (unlike Images) requires auth: fetch with `bytes`, not `img()`
        format!(
            "{}/Videos/{}/Trickplay/{}/{tile}.jpg?mediaSourceId={}",
            self.server, item.id, info.width, item.id
        )
    }

    /// 16:9 art. Episode: still, Series thumb, Series backdrop. Movie: thumb, backdrop, poster.
    pub fn wide_image_url(&self, item: &Item) -> Option<String> {
        let own = |kind: &'static str, tag: Option<&String>| {
            tag.map(|t| (item.id.clone(), kind, t.clone()))
        };
        let parent = |kind: &'static str, id: &Option<String>, tag: Option<&String>| {
            id.clone().zip(tag.cloned()).map(|(id, t)| (id, kind, t))
        };
        let pick = if item.kind == Kind::Episode {
            own("Primary", item.image_tags.get("Primary"))
                .or_else(|| {
                    parent(
                        "Thumb",
                        &item.parent_thumb_item_id,
                        item.parent_thumb_image_tag.as_ref(),
                    )
                })
                .or_else(|| {
                    parent(
                        "Backdrop/0",
                        &item.parent_backdrop_item_id,
                        item.parent_backdrop_image_tags.first(),
                    )
                })
        } else {
            own("Thumb", item.image_tags.get("Thumb"))
                .or_else(|| own("Backdrop/0", item.backdrop_image_tags.first()))
                .or_else(|| own("Primary", item.image_tags.get("Primary")))
        };
        let (id, kind, tag) = pick?;
        // wide_w is 288 pt; 600 px covers a 2x display
        Some(format!(
            "{}/Items/{id}/Images/{kind}?fillWidth=600&quality=90&tag={tag}",
            self.server
        ))
    }

    /// Raw bytes of a URL from this API (e.g. artwork, a scrub tile, a subtitle file),
    /// fetched with the session header.
    pub async fn bytes(&self, url: &str) -> Result<Vec<u8>> {
        let request = Request::builder()
            .uri(url)
            .header("Authorization", self.auth_header())
            .body(AsyncBody::empty())?;
        Ok(read_limited(self.send(request).await?, MAX_ASSET).await?)
    }

    /// Full-width backdrop art for detail pages.
    /// Own backdrop, else (an Episode's) its Series' one.
    pub fn backdrop_url(&self, item: &Item) -> Option<String> {
        let (id, tag) = match item.backdrop_image_tags.first() {
            Some(tag) => (&item.id, tag),
            None => (
                item.parent_backdrop_item_id.as_ref()?,
                item.parent_backdrop_image_tags.first()?,
            ),
        };
        Some(format!(
            "{}/Items/{id}/Images/Backdrop/0?fillWidth=1920&quality=85&tag={tag}",
            self.server
        ))
    }

    /// Title logo (transparent title art) for the hero.
    pub fn logo_url(&self, item: &Item) -> Option<String> {
        let tag = item.image_tags.get("Logo")?;
        Some(format!(
            "{}/Items/{}/Images/Logo?maxWidth=800&quality=90&tag={tag}",
            self.server, item.id
        ))
    }

    pub fn person_image_url(&self, person: &Person) -> Option<String> {
        let tag = person.primary_image_tag.as_ref()?;
        Some(format!(
            "{}/Items/{}/Images/Primary?fillWidth=128&quality=90&tag={tag}",
            self.server, person.id
        ))
    }

    pub fn poster_url(&self, item: &Item) -> Option<String> {
        let tag = item.image_tags.get("Primary")?;
        // 340x510: six to a 1024x1024 page of gpui's texture atlas, against two at 400,
        // and about as sharp as the widest card shows at 2x
        Some(format!(
            "{}/Items/{}/Images/Primary?fillWidth=340&quality=90&tag={tag}",
            self.server, item.id
        ))
    }
}

/// `url` (an image URL from this API) blurred server-side, for spoilers; gpui can't blur.
pub fn blurred(url: &str) -> String {
    format!("{url}&blur=30")
}

#[cfg(test)]
mod tests {
    use super::blurred;
    use crate::jellyfin::{Api, Item, Session};
    use std::sync::Arc;

    #[test]
    fn logo_url_needs_a_logo_tag() {
        let (tx, _rx) = futures::channel::mpsc::unbounded();
        let session = Session {
            server: "http://s".into(),
            user_id: "u1".into(),
            user_name: "mahi".into(),
            token: "tok".into(),
        };
        let http = Arc::new(reqwest_client::ReqwestClient::new());
        let api = Api::new(http, session, "http://s".into(), "dev".into(), tx);
        let item = |tags| -> Item {
            serde_json::from_value(
                serde_json::json!({"Id": "i", "Name": "Movie", "ImageTags": tags}),
            )
            .unwrap()
        };

        assert_eq!(
            api.logo_url(&item(serde_json::json!({"Primary": "p"}))),
            None
        );
        assert_eq!(
            api.logo_url(&item(serde_json::json!({"Logo": "l"})))
                .as_deref(),
            Some("http://s/Items/i/Images/Logo?maxWidth=800&quality=90&tag=l")
        );
    }

    #[::core::prelude::v1::test]
    fn artwork_and_other_assets_over_the_cap_are_refused() {
        use std::io::{BufRead as _, BufReader, Write as _};
        use std::net::TcpListener;

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let server = format!("http://{}", listener.local_addr().unwrap());
        let serve = std::thread::spawn(move || {
            let mut reader = BufReader::new(listener.accept().unwrap().0);
            let mut head = String::new();
            while reader.read_line(&mut head).unwrap() > 0 && !head.ends_with("\r\n\r\n") {}
            // one byte over, declared and never sent: it has to be refused on sight
            let over = super::MAX_ASSET + 1;
            let answer =
                format!("HTTP/1.1 200 OK\r\nContent-Length: {over}\r\nConnection: close\r\n\r\n");
            reader.get_mut().write_all(answer.as_bytes()).unwrap();
        });
        let (tx, _rx) = futures::channel::mpsc::unbounded();
        let session = Session {
            server: server.clone(),
            user_id: "u1".into(),
            user_name: "mahi".into(),
            token: "tok".into(),
        };
        let http = Arc::new(reqwest_client::ReqwestClient::new());
        let api = Api::new(http, session, server.clone(), "dev".into(), tx);

        let err = futures::executor::block_on(api.bytes(&server)).unwrap_err();

        serve.join().unwrap();
        assert!(err.to_string().contains("larger than the 32 MB"), "{err}");
    }

    #[::core::prelude::v1::test]
    fn scrub_tiles_authenticate_by_header_not_url() {
        use std::io::{BufRead as _, BufReader, Write as _};
        use std::net::TcpListener;

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let server = format!("http://{}", listener.local_addr().unwrap());
        let request = std::thread::spawn(move || {
            let mut reader = BufReader::new(listener.accept().unwrap().0);
            let mut head = String::new();
            while reader.read_line(&mut head).unwrap() > 0 && !head.ends_with("\r\n\r\n") {}
            reader
                .get_mut()
                .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok")
                .unwrap();
            head
        });
        let (tx, _rx) = futures::channel::mpsc::unbounded();
        let session = Session {
            server: server.clone(),
            user_id: "u1".into(),
            user_name: "mahi".into(),
            token: "fake-token".into(),
        };
        let http = Arc::new(crate::http_client());
        let api = Api::new(http, session, server.clone(), "dev".into(), tx);
        let item: crate::jellyfin::PlaybackItem =
            serde_json::from_value(serde_json::json!({"Id": "i"})).unwrap();
        let info = crate::jellyfin::TrickplayInfo {
            width: 320,
            height: 180,
            tile_width: 10,
            tile_height: 10,
            thumbnail_count: 100,
            interval: 10_000,
        };

        let url = api.trickplay_tile_url(&item, &info, 3);
        assert_eq!(
            url,
            format!("{server}/Videos/i/Trickplay/320/3.jpg?mediaSourceId=i")
        );
        assert_eq!(futures::executor::block_on(api.bytes(&url)).unwrap(), b"ok");
        let head = request.join().unwrap().to_ascii_lowercase();
        let (line, headers) = head.split_once("\r\n").unwrap();
        assert!(!line.contains("fake-token") && !line.contains("api_key"));
        assert!(headers.contains("authorization: mediabrowser"));
        assert!(headers.contains(r#"token="fake-token""#));
    }

    #[::core::prelude::v1::test]
    fn blurred_adds_server_blur_to_image_url() {
        assert_eq!(
            blurred("http://s/Items/x/Images/Primary?fillWidth=320&tag=t"),
            "http://s/Items/x/Images/Primary?fillWidth=320&tag=t&blur=30"
        );
    }
}
