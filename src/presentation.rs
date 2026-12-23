//! 按本步可见事件生成棋子滑行与碰子演出。

use alloc::string::ToString;
use plugin_sdk::{abi::*, CueBuilder, PresentationBuilder};

pub fn project(events: &[GameEvent]) -> Option<Presentation> {
    let moved = events.iter().find(|e| e.event_type == "piece_moved")?;
    let from = moved.payload["from"].as_u64()?;
    let to = moved.payload["to"].as_u64()?;
    let asset = moved.payload["asset"].as_str().unwrap_or("back-red");
    let mut batch = PresentationBuilder::new(moved.seq.to_string());
    batch.push(
        CueBuilder::new(MotionKind::Move)
            .subject(MotionSubject::asset(asset, None))
            .from(BoardAnchor::custom(from.to_string()))
            .to(BoardAnchor::custom(to.to_string())),
    );
    if moved.payload["combat"].as_bool() == Some(true) {
        batch.push(
            CueBuilder::new(MotionKind::Highlight)
                .to(BoardAnchor::custom(to.to_string()))
                .title(moved.payload["summary"].as_str().unwrap_or("碰子")),
        );
    }
    batch.build()
}
