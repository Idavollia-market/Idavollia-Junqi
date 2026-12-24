//! 按本步可见事件生成棋子滑行与碰子演出。

use alloc::string::ToString;
use plugin_sdk::{abi::*, CueBuilder, PresentationBuilder};

pub fn project(events: &[GameEvent]) -> Option<Presentation> {
    if let Some(flip) = events.iter().find(|e| e.event_type == "piece_flipped") {
        let cell = flip.payload["cell"].as_u64()?;
        let mut batch = PresentationBuilder::new(flip.seq.to_string());
        batch.push(CueBuilder::new(MotionKind::Highlight)
            .to(BoardAnchor::custom(cell.to_string()))
            .title(flip.payload["summary"].as_str().unwrap_or("翻棋")));
        return batch.build();
    }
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
