//! 对局状态、布阵、走子、碰子与胜负。

use alloc::{format, string::{String, ToString}, vec, vec::Vec};
use plugin_sdk::abi::*;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::board::{place_default, valid_setup, Board, RankPlace, Site};
use crate::pieces::{clash, side_key, side_name, Clash, Rank};

/// 开局配置。
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Config {
    pub mode: String,
}

impl Config {
    pub fn read(value: Value, players: usize) -> Result<(Self, bool, bool), AbiError> {
        let cfg = if value.is_null() || value.as_object().is_some_and(|o| o.is_empty()) {
            json!({"mode": "auto"})
        } else {
            value
        };
        let mut parsed: Self = serde_json::from_value(cfg)
            .map_err(|_| AbiError::new("invalid_config", "开局配置无法解析。"))?;
        // 旧房间配置沿用原二人明棋选项，新局统一进入翻棋。
        if parsed.mode == "open" {
            parsed.mode = "flip".into();
        }
        let mode = parsed.mode.as_str();
        if !matches!(mode, "auto" | "dark" | "flip" | "four") {
            return Err(AbiError::new("invalid_config", "玩法只能是自动、二人暗棋、翻棋或四国军棋。"));
        }
        let (four, flip) = match (players, mode) {
            (2, "auto" | "dark") => (false, false),
            (2, "flip") => (false, true),
            (4, "auto" | "four") => (true, false),
            (2, "four") => {
                return Err(AbiError::new("invalid_config", "四国军棋需要四名玩家。"));
            }
            (4, "dark" | "flip") => {
                return Err(AbiError::new("invalid_config", "二人暗棋和翻棋需要两名玩家。"));
            }
            _ => {
                return Err(AbiError::new(
                    "invalid_players",
                    "军棋只支持两人或四人，三人局无法开局。",
                ));
            }
        };
        Ok((parsed, four, flip))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Stage {
    Deploy,
    Play,
    Over,
}

impl Stage {
    pub fn key(self) -> &'static str {
        match self {
            Stage::Deploy => "deploy",
            Stage::Play => "play",
            Stage::Over => "over",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Seat {
    pub actor_id: String,
    pub seat_no: u32,
    pub display_name: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Piece {
    pub side: u8,
    pub rank: u8,
    pub cell: Option<u16>,
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub covered: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Game {
    pub room: String,
    pub config: Config,
    pub four: bool,
    #[serde(default)]
    pub flip: bool,
    /// 翻棋以第一枚工兵定色。定色前 turn 表示座位下标，之后表示军色。
    pub red_seat: Option<usize>,
    pub seats: Vec<Seat>,
    pub pieces: Vec<Piece>,
    pub deployed: Vec<bool>,
    pub alive: Vec<bool>,
    pub flag_shown: Vec<bool>,
    pub turn: usize,
    pub stage: Stage,
    pub ply: u32,
    pub idle: u32,
    pub last: String,
    pub result: Option<VictoryResult>,
}

impl Game {
    pub fn board(&self) -> Board {
        Board::new(self.four)
    }

    pub fn new(room: String, seats: Vec<Seat>, config: Config, four: bool, flip: bool, rng: &mut impl plugin_sdk::PluginRng) -> Self {
        let n = seats.len();
        let board = Board::new(four);
        let mut pieces = Vec::new();
        for side in 0..n as u8 {
            for (cell, RankPlace(rank)) in place_default(&board, side) {
                pieces.push(Piece {
                    side,
                    rank,
                    cell: Some(cell),
                    covered: flip,
                });
            }
        }
        if flip {
            // 只洗棋子，格位顺序固定，避免通过列表顺序推断扣子的阵营或军衔。
            let cells: Vec<_> = pieces.iter().map(|p| p.cell).collect();
            rng.shuffle(&mut pieces);
            for (piece, cell) in pieces.iter_mut().zip(cells) {
                piece.cell = cell;
            }
        }
        Self {
            room,
            config,
            four,
            flip,
            red_seat: None,
            seats,
            pieces,
            deployed: vec![flip; n],
            alive: vec![true; n],
            flag_shown: vec![false; n],
            turn: 0,
            stage: if flip { Stage::Play } else { Stage::Deploy },
            ply: u32::from(flip),
            idle: 0,
            last: if flip {
                "轮流翻棋，先翻出工兵者执该颜色。".into()
            } else {
                "各方同时布阵，确认后锁定阵型。全员就绪后红军先行。".into()
            },
            result: None,
        }
    }

    pub fn phase(&self) -> Phase {
        Phase {
            name: self.stage.key().into(),
            round_num: self.ply.max(1),
            floor_mode: if self.stage == Stage::Deploy {
                FloorMode::Concurrent
            } else {
                FloorMode::Sequential
            },
            active_speaker_id: if self.stage != Stage::Play {
                None
            } else {
                Some(self.seats[self.seat_index(self.turn)].actor_id.clone())
            },
        }
    }

    pub fn occ(&self, board: &Board) -> Vec<Option<usize>> {
        let mut occ = vec![None; board.len()];
        for (i, p) in self.pieces.iter().enumerate() {
            if let Some(cell) = p.cell {
                occ[cell as usize] = Some(i);
            }
        }
        occ
    }

    pub fn side_of(&self, actor: &str) -> Option<usize> {
        self.seats.iter().position(|s| s.actor_id == actor)
            .map(|seat| seat ^ self.red_seat.unwrap_or(0))
    }

    pub fn seat_index(&self, side: usize) -> usize {
        side ^ self.red_seat.unwrap_or(0)
    }

    pub fn pending_color(&self) -> bool {
        self.flip && self.red_seat.is_none()
    }

    pub fn covered_cells(&self) -> Vec<u16> {
        self.pieces.iter().filter(|p| p.covered).filter_map(|p| p.cell).collect()
    }

    pub fn mines_left(&self, side: u8) -> usize {
        self.pieces.iter().filter(|p| {
            p.side == side && p.rank == Rank::Mine as u8 && p.cell.is_some()
        }).count()
    }

    fn allied(&self, a: u8, b: u8) -> bool {
        if a == b {
            return true;
        }
        self.four && (a % 2 == b % 2)
    }

    pub fn legal_moves(&self, side: u8) -> Vec<(u16, u16)> {
        let board = self.board();
        self.moves_on(side, &board, &rail_lines(&board))
    }

    /// 单次投影中棋盘、铁路与合法行动共用同一份拓扑。
    pub(crate) fn moves_on(&self, side: u8, board: &Board, lines: &[Vec<u16>]) -> Vec<(u16, u16)> {
        if self.pending_color() {
            return Vec::new();
        }
        let occ = self.occ(board);
        let mut out = Vec::new();
        for (idx, piece) in self.pieces.iter().enumerate() {
            if piece.covered || piece.side != side {
                continue;
            }
            let Some(from) = piece.cell else { continue };
            let rank = Rank::from_u8(piece.rank).unwrap();
            if !rank.movable() || (!self.flip && board.is_hq(from)) {
                continue;
            }
            let mut dests = Vec::new();
            self.collect_dests(board, &occ, idx, from, rank, lines, &mut dests);
            dests.sort_unstable();
            dests.dedup();
            for to in dests {
                out.push((from, to));
            }
        }
        out
    }

    fn collect_dests(
        &self,
        board: &Board,
        occ: &[Option<usize>],
        idx: usize,
        from: u16,
        rank: Rank,
        lines: &[Vec<u16>],
        dests: &mut Vec<u16>,
    ) {
        let side = self.pieces[idx].side;
        for &nb in &board.road[from as usize] {
            if self.can_land(board, occ, side, nb) {
                dests.push(nb);
            }
        }
        if !board.nodes[from as usize].rail {
            return;
        }
        if rank == Rank::Engineer {
            let mut stack = vec![from];
            let mut seen = vec![false; board.len()];
            seen[from as usize] = true;
            while let Some(cur) = stack.pop() {
                for &nb in &board.rail[cur as usize] {
                    if seen[nb as usize] {
                        continue;
                    }
                    seen[nb as usize] = true;
                    if occ[nb as usize].is_some() {
                        if self.can_land(board, occ, side, nb) {
                            dests.push(nb);
                        }
                        continue;
                    }
                    dests.push(nb);
                    stack.push(nb);
                }
            }
        } else {
            for line in lines {
                let Some(pos) = line.iter().position(|&c| c == from) else {
                    continue;
                };
                for dir in [-1isize, 1] {
                    let mut i = pos as isize + dir;
                    while i >= 0 && (i as usize) < line.len() {
                        let nb = line[i as usize];
                        if let Some(_) = occ[nb as usize] {
                            if self.can_land(board, occ, side, nb) {
                                dests.push(nb);
                            }
                            break;
                        }
                        dests.push(nb);
                        i += dir;
                    }
                }
            }
        }
    }

    fn can_land(&self, board: &Board, occ: &[Option<usize>], side: u8, to: u16) -> bool {
        match occ[to as usize] {
            None => true,
            Some(i) => {
                let target = &self.pieces[i];
                if target.covered || self.allied(side, target.side) {
                    return false;
                }
                if self.flip && target.rank == Rank::Flag as u8 && self.mines_left(target.side) > 0 {
                    return false;
                }
                !board.is_camp(to)
            }
        }
    }

    fn setup_cells(&self, side: u8) -> Vec<(u16, u8)> {
        let mut cells: Vec<_> = self
            .pieces
            .iter()
            .filter(|p| p.side == side)
            .filter_map(|p| p.cell.map(|c| (c, p.rank)))
            .collect();
        cells.sort_unstable();
        cells
    }

    fn next_alive(&self, from: usize) -> usize {
        let n = self.seats.len();
        for step in 1..=n {
            let i = (from + step) % n;
            if self.alive[i] {
                return i;
            }
        }
        from
    }

    /// 行动资格由布阵确认状态或行棋轮次决定，投影、校验和代行共用。
    pub(crate) fn can_act(&self, side: usize) -> bool {
        match self.stage {
            Stage::Deploy => !self.deployed[side],
            Stage::Play => self.turn == side,
            Stage::Over => false,
        }
    }

    fn flag_cell(&self, side: u8) -> Option<u16> {
        self.pieces
            .iter()
            .find(|p| p.side == side && p.rank == Rank::Flag as u8)
            .and_then(|p| p.cell)
    }

    fn eliminate(&mut self, side: u8, events: &mut Vec<NewEvent>, reason: &str) {
        if !self.alive[side as usize] {
            return;
        }
        self.alive[side as usize] = false;
        for p in &mut self.pieces {
            if p.side == side {
                p.cell = None;
            }
        }
        events.push(event(
            "army_fallen",
            Some(self.seats[self.seat_index(side as usize)].actor_id.clone()),
            json!({"side": side, "reason": reason, "summary": format!("{}出局。", side_name(side, self.four))}),
        ));
        self.check_end();
    }

    fn check_end(&mut self) {
        if self.result.is_some() {
            self.stage = Stage::Over;
            return;
        }
        if self.four {
            let ns = self.alive[0] || self.alive[2];
            let ew = self.alive[1] || self.alive[3];
            if ns && ew {
                return;
            }
            let (winners, team, summary) = if ns {
                (vec![0usize, 2], "sn", "南北联军获胜。")
            } else if ew {
                (vec![1usize, 3], "ew", "东西联军获胜。")
            } else {
                (vec![], "", "双方同归于尽，本局和棋。")
            };
            self.finish(winners, team, "team_down", summary);
        } else if self.alive.iter().filter(|a| **a).count() <= 1 {
            if let Some(win) = self.alive.iter().position(|a| *a) {
                self.finish(
                    vec![win],
                    side_key(win as u8, false),
                    "flag_or_stuck",
                    &format!("{}获胜。", side_name(win as u8, false)),
                );
            } else {
                self.finish(vec![], "", "draw", "双方均无法继续，本局和棋。");
            }
        }
    }

    fn finish(&mut self, winners: Vec<usize>, team: &str, reason: &str, summary: &str) {
        self.stage = Stage::Over;
        self.result = Some(VictoryResult {
            winning_teams: if team.is_empty() {
                vec![]
            } else {
                vec![team.into()]
            },
            winner_ids: winners
                .into_iter()
                .map(|i| self.seats[self.seat_index(i)].actor_id.clone())
                .collect(),
            reason: reason.into(),
            summary: summary.into(),
        });
        self.last = summary.into();
    }

    fn ensure_can_act(&mut self, events: &mut Vec<NewEvent>) {
        if self.stage != Stage::Play {
            return;
        }
        let limit = if self.four { 80 } else { 31 };
        if !self.flip && self.idle >= limit {
            let side = self.turn as u8;
            self.eliminate(side, events, "idle");
        }
        let mut guard = 0;
        while self.stage == Stage::Play && guard < 8 {
            guard += 1;
            if !self.alive[self.turn] {
                self.turn = self.next_alive(self.turn);
                continue;
            }
            if !self.pieces.iter().any(|p| p.covered) && self.legal_moves(self.turn as u8).is_empty() {
                let side = self.turn as u8;
                self.eliminate(side, events, "stuck");
                if self.stage == Stage::Play {
                    self.turn = self.next_alive(self.turn);
                }
                continue;
            }
            break;
        }
        if self.ply >= (if self.flip { 361 } else { 360 }) && self.stage == Stage::Play {
            self.finish(vec![], "", "ply_limit", "步数达到上限，本局和棋。");
        }
    }

    pub fn parse(&self, actor: &str, action: &GameAction) -> Result<Cmd, String> {
        let Some(side) = self.side_of(actor) else {
            return Err("不是本局玩家。".into());
        };
        if !self.can_act(side) {
            return Err(match self.stage {
                Stage::Deploy => "已确认布阵，阵型已锁定。",
                Stage::Play => "还没有轮到你。",
                Stage::Over => "本局已经结束。",
            }.into());
        }
        match (self.stage, action.action_type.as_str()) {
            (Stage::Deploy, "ready") => {
                // 草稿仅在客户端编辑。最终阵型按本方格号升序提交，不能指定其他席位或格位。
                let mut cells = self.setup_cells(side as u8);
                match &action.payload {
                    Value::Null => {}
                    Value::Object(fields) if fields.is_empty() => {}
                    Value::Object(fields) if fields.len() == 1 && fields.contains_key("formation") => {
                        let ranks = fields["formation"].as_array()
                            .filter(|r| r.len() == cells.len()).ok_or("阵型需要 25 枚棋子。")?;
                        for ((_, rank), value) in cells.iter_mut().zip(ranks) {
                            *rank = value.as_u64().and_then(|n| u8::try_from(n).ok())
                                .ok_or("无效的棋子编号。")?;
                        }
                    }
                    _ => return Err("请提交本方阵型或使用默认阵型。".into()),
                }
                valid_setup(&self.board(), side as u8, &cells).map_err(|e| e.to_string())?;
                Ok(Cmd::Ready { side, cells })
            }
            (Stage::Play, "flip") if self.flip => {
                let cell = action.payload["cell"].as_u64()
                    .and_then(|n| u16::try_from(n).ok()).ok_or("请选择一枚扣子。")?;
                if action.payload.as_object().is_none_or(|o| o.len() != 1)
                    || !self.covered_cells().contains(&cell) {
                    return Err("只能翻开一枚尚未亮出的棋子。".into());
                }
                Ok(Cmd::Flip { cell })
            }
            (Stage::Play, "march") => {
                let from = action.payload["from"].as_u64().and_then(|n| u16::try_from(n).ok()).ok_or("请选择要走的棋子。")?;
                let to = action.payload["to"].as_u64().and_then(|n| u16::try_from(n).ok()).ok_or("请选择落点。")?;
                if !self
                    .legal_moves(side as u8)
                    .iter()
                    .any(|&(f, t)| f == from && t == to)
                {
                    return Err("这步棋不符合行棋规则。".into());
                }
                Ok(Cmd::March { from, to })
            }
            _ => Err("当前阶段不能执行该动作。".into()),
        }
    }

    pub fn apply(&mut self, actor: &str, cmd: Cmd, events: &mut Vec<NewEvent>) {
        match cmd {
            Cmd::Ready { side, cells } => {
                // 只改变对应格子的兵种，公开列表的格位顺序保持不变。
                for piece in self.pieces.iter_mut().filter(|p| p.side as usize == side) {
                    let pos = cells.binary_search_by_key(&piece.cell.unwrap(), |&(c, _)| c).unwrap();
                    piece.rank = cells[pos].1;
                }
                self.deployed[side] = true;
                events.push(event(
                    "army_ready",
                    Some(actor.into()),
                    json!({"side": side, "summary": format!("{}布阵完毕。", side_name(side as u8, self.four))}),
                ));
                let ready = self.deployed.iter().filter(|&&done| done).count();
                if ready < self.seats.len() {
                    self.last = format!("已有 {ready}/{} 方确认布阵，等待其他玩家。", self.seats.len());
                } else {
                    self.stage = Stage::Play;
                    self.turn = 0;
                    self.ply = 1;
                    self.last = format!("{}先行。", side_name(0, self.four));
                    events.push(event(
                        "battle_start",
                        None,
                        json!({"summary": self.last}),
                    ));
                    self.ensure_can_act(events);
                }
            }
            Cmd::Flip { cell } => {
                let piece = self.pieces.iter_mut().find(|p| p.cell == Some(cell)).unwrap();
                piece.covered = false;
                let side = piece.side;
                let rank = Rank::from_u8(piece.rank).unwrap();
                let name = side_name(side, false);
                let player = &self.seats[self.seat_index(self.turn)].display_name;
                self.last = format!("{player} 翻开格 {cell} 的{name}{}。", rank.name());
                if rank == Rank::Flag {
                    self.flag_shown[side as usize] = true;
                }
                if self.pending_color() && rank == Rank::Engineer {
                    self.red_seat = Some(self.turn ^ side as usize);
                    self.turn = side as usize;
                    self.last = format!("{player} 翻出首枚工兵，执{name}。");
                }
                events.push(event("piece_flipped", Some(actor.into()), json!({
                    "cell": cell, "side": side, "rank": rank as u8,
                    "red_seat": self.red_seat, "summary": self.last,
                })));
                self.idle = 0;
                self.ply += 1;
                self.turn = self.next_alive(self.turn);
                self.ensure_can_act(events);
            }
            Cmd::March { from, to } => self.march(actor, from, to, events),
        }
    }

    fn march(&mut self, actor: &str, from: u16, to: u16, events: &mut Vec<NewEvent>) {
        let board = self.board();
        let occ = self.occ(&board);
        let ai = occ[from as usize].unwrap();
        let attacker_side = self.pieces[ai].side;
        let attacker_rank = Rank::from_u8(self.pieces[ai].rank).unwrap();
        let mut combat = false;
        let mut result = "move";
        if let Some(di) = occ[to as usize] {
            combat = true;
            let defender_rank = Rank::from_u8(self.pieces[di].rank).unwrap();
            let defender_side = self.pieces[di].side;
            match clash(attacker_rank, defender_rank) {
                Clash::AttackerWins => {
                    result = "win";
                    self.pieces[di].cell = None;
                    self.pieces[ai].cell = Some(to);
                    self.after_loss(defender_side, defender_rank, events);
                    if defender_rank == Rank::Flag {
                        self.eliminate(defender_side, events, "flag");
                    }
                }
                Clash::DefenderWins => {
                    result = "lose";
                    self.pieces[ai].cell = None;
                    self.after_loss(attacker_side, attacker_rank, events);
                }
                Clash::BothDie => {
                    result = "both";
                    self.pieces[ai].cell = None;
                    self.pieces[di].cell = None;
                    self.after_loss(attacker_side, attacker_rank, events);
                    self.after_loss(defender_side, defender_rank, events);
                    if defender_rank == Rank::Flag {
                        self.eliminate(defender_side, events, "flag");
                    }
                    if attacker_rank == Rank::Flag {
                        self.eliminate(attacker_side, events, "flag");
                    }
                }
            }
        } else {
            self.pieces[ai].cell = Some(to);
        }
        if combat {
            self.idle = 0;
        } else {
            self.idle += 1;
        }
        self.ply += 1;
        let summary = if combat {
            format!(
                "{}从 {} 进攻 {}，结果：{}。",
                side_name(attacker_side, self.four),
                from,
                to,
                match result {
                    "win" => "攻方胜",
                    "lose" => "攻方败",
                    _ => "同尽",
                }
            )
        } else {
            format!(
                "{}从 {} 走到 {}。",
                side_name(attacker_side, self.four),
                from,
                to
            )
        };
        self.last = summary.clone();
        let mut payload = json!({
            "from": from,
            "to": to,
            "side": attacker_side,
            "combat": combat,
            "result": result,
            "summary": summary,
            "asset": if self.flip {
                format!("{}-{}", side_key(attacker_side, self.four), attacker_rank.key())
            } else {
                format!("back-{}", side_key(attacker_side, self.four))
            }
        });
        if self.flip {
            payload["rank"] = json!(attacker_rank as u8);
        }
        events.push(event("piece_moved", Some(actor.into()), payload));
        if self.stage != Stage::Over {
            self.turn = self.next_alive(self.turn);
            self.ensure_can_act(events);
        }
    }

    fn after_loss(&mut self, side: u8, rank: Rank, events: &mut Vec<NewEvent>) {
        if !self.flip && rank == Rank::Commander && !self.flag_shown[side as usize] {
            self.flag_shown[side as usize] = true;
            if let Some(cell) = self.flag_cell(side) {
                events.push(event(
                    "flag_revealed",
                    None,
                    json!({"side": side, "cell": cell, "summary": format!("{}司令阵亡，军旗位置公开。", side_name(side, self.four))}),
                ));
            }
        }
    }

    pub fn fallback(&self, actor: &str) -> Option<GameAction> {
        let side = self.side_of(actor)?;
        if !self.can_act(side) {
            return None;
        }
        if self.stage == Stage::Deploy {
            return Some(GameAction {
                action_type: "ready".into(),
                payload: json!({}),
                client_req_id: None,
                expected_phase_seq: None,
            });
        }
        // 兜底只依据公开格号翻棋，全部翻完后才按可见目标行军。
        if let Some(cell) = self.covered_cells().first() {
            return Some(GameAction {
                action_type: "flip".into(),
                payload: json!({"cell":cell}),
                client_req_id: None,
                expected_phase_seq: None,
            });
        }
        let board = self.board();
        let moves = self.moves_on(side as u8, &board, &rail_lines(&board));
        let occ = self.occ(&board);
        let pick = moves
            .iter()
            .copied()
            .find(|&(_, to)| occ[to as usize].is_some())
            .or_else(|| {
                let mut best = None;
                let mut best_d = i16::MAX;
                let targets: Vec<_> = self
                    .pieces
                    .iter()
                    .filter(|p| p.rank == Rank::Flag as u8 && p.cell.is_some() && !self.allied(side as u8, p.side))
                    .filter_map(|p| p.cell)
                    .collect();
                for (from, to) in moves.iter().copied() {
                    let node = board.nodes[to as usize];
                    let d = targets
                        .iter()
                        .map(|&c| {
                            let t = board.nodes[c as usize];
                            (node.x as i16 - t.x as i16).abs() + (node.y as i16 - t.y as i16).abs()
                        })
                        .min()
                        .unwrap_or(0);
                    if d < best_d {
                        best_d = d;
                        best = Some((from, to));
                    }
                }
                best
            })
            .or_else(|| moves.first().copied())?;
        Some(GameAction {
            action_type: "march".into(),
            payload: json!({"from": pick.0, "to": pick.1}),
            client_req_id: None,
            expected_phase_seq: None,
        })
    }
}

pub enum Cmd {
    Ready { side: usize, cells: Vec<(u16, u8)> },
    Flip { cell: u16 },
    March { from: u16, to: u16 },
}

pub fn event(kind: &str, actor: Option<String>, payload: Value) -> NewEvent {
    NewEvent {
        event_type: kind.into(),
        actor_id: actor,
        payload,
        visibility: VisibilityScope::Public,
    }
}

/// 非工兵铁路直行所沿的直线。
pub fn rail_lines(board: &Board) -> Vec<Vec<u16>> {
    let mut lines = Vec::new();
    if !board.four {
        let id = |r: u8, c: u8| (r as u16) * 5 + c as u16;
        for r in [1u8, 5, 6, 10] {
            lines.push((0..5).map(|c| id(r, c)).collect());
        }
        for c in [0u8, 4] {
            lines.push((1..11).map(|r| id(r, c)).collect());
        }
        lines.push(vec![id(5, 2), id(6, 2)]);
        return lines;
    }
    let mut grid = [[None; 17]; 17];
    for (id, node) in board.nodes.iter().enumerate() {
        grid[node.y as usize][node.x as usize] = Some(id as u16);
    }
    let find = |x: i8, y: i8| grid[y as usize][x as usize];
    // 各家半场横纵铁路
    for y in [1i8, 5] {
        lines.push((6..11).filter_map(|x| find(x, y)).collect());
    }
    for y in [11i8, 15] {
        lines.push((6..11).filter_map(|x| find(x, y)).collect());
    }
    for x in [6i8, 10] {
        lines.push((1..6).filter_map(|y| find(x, y)).collect());
        lines.push((11..16).filter_map(|y| find(x, y)).collect());
    }
    for x in [1i8, 5] {
        lines.push((6..11).filter_map(|y| find(x, y)).collect());
    }
    for x in [11i8, 15] {
        lines.push((6..11).filter_map(|y| find(x, y)).collect());
    }
    for y in [6i8, 10] {
        lines.push((1..6).filter_map(|x| find(x, y)).collect());
        lines.push((11..16).filter_map(|x| find(x, y)).collect());
    }
    // 九宫及其贯通前线的直线
    for y in 7..10 {
        let mut line = Vec::new();
        if let Some(c) = find(5, y) {
            line.push(c);
        }
        for x in 7..10 {
            if let Some(c) = find(x, y) {
                line.push(c);
            }
        }
        if let Some(c) = find(11, y) {
            line.push(c);
        }
        lines.push(line);
    }
    for x in 7..10 {
        let mut line = Vec::new();
        if let Some(c) = find(x, 5) {
            line.push(c);
        }
        for y in 7..10 {
            if let Some(c) = find(x, y) {
                line.push(c);
            }
        }
        if let Some(c) = find(x, 11) {
            line.push(c);
        }
        lines.push(line);
    }
    lines.retain(|l| l.len() >= 2);
    lines
}

#[allow(dead_code)]
fn _site_name(site: Site) -> &'static str {
    match site {
        Site::Post => "兵站",
        Site::Camp => "行营",
        Site::Hq => "大本营",
    }
}
