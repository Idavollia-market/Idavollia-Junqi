//! 二人与四国军棋棋盘拓扑：兵站、行营、大本营、公路与铁路。

use alloc::{vec, vec::Vec};

/// 停靠点种类。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Site {
    Post,
    Camp,
    Hq,
}

/// 一处停靠点。
#[derive(Clone, Copy, Debug)]
pub struct Node {
    pub x: i8,
    pub y: i8,
    pub site: Site,
    pub rail: bool,
    pub owner_home: Option<u8>,
    pub local_row: Option<u8>,
}

/// 棋盘。
#[derive(Clone, Debug)]
pub struct Board {
    pub four: bool,
    pub nodes: Vec<Node>,
    pub road: Vec<Vec<u16>>,
    pub rail: Vec<Vec<u16>>,
}

impl Board {
    pub fn new(four: bool) -> Self {
        if four {
            build_four()
        } else {
            build_two()
        }
    }

    pub fn len(&self) -> usize {
        self.nodes.len()
    }

    pub fn is_camp(&self, i: u16) -> bool {
        self.nodes[i as usize].site == Site::Camp
    }

    pub fn is_hq(&self, i: u16) -> bool {
        self.nodes[i as usize].site == Site::Hq
    }

    pub fn home_cells(&self, side: u8) -> Vec<u16> {
        self.nodes
            .iter()
            .enumerate()
            .filter(|(_, n)| n.owner_home == Some(side) && n.site != Site::Camp)
            .map(|(i, _)| i as u16)
            .collect()
    }

    pub fn hq_cells(&self, side: u8) -> Vec<u16> {
        self.nodes
            .iter()
            .enumerate()
            .filter(|(_, n)| n.owner_home == Some(side) && n.site == Site::Hq)
            .map(|(i, _)| i as u16)
            .collect()
    }
}

fn link(adj: &mut [Vec<u16>], a: u16, b: u16) {
    if a == b {
        return;
    }
    if !adj[a as usize].contains(&b) {
        adj[a as usize].push(b);
        adj[b as usize].push(a);
    }
}

fn empty_adj(n: usize) -> Vec<Vec<u16>> {
    vec![Vec::new(); n]
}

/// 半场局部坐标：row 0 为底线，row 5 为前线；col 0..=4。
fn half_site(row: u8, col: u8) -> Site {
    if row == 0 && (col == 1 || col == 3) {
        Site::Hq
    } else if matches!((row, col), (2, 1) | (2, 3) | (3, 2) | (4, 1) | (4, 3)) {
        Site::Camp
    } else {
        Site::Post
    }
}

fn half_rail(row: u8, col: u8) -> bool {
    row == 1 || row == 5 || ((col == 0 || col == 4) && row >= 1)
}

fn add_half_links(
    road: &mut [Vec<u16>],
    rail: &mut [Vec<u16>],
    id: impl Fn(u8, u8) -> u16,
    nodes: &[Node],
) {
    for row in 0..6u8 {
        for col in 0..5u8 {
            let a = id(row, col);
            if col + 1 < 5 {
                link(road, a, id(row, col + 1));
            }
            if row + 1 < 6 {
                link(road, a, id(row + 1, col));
            }
            if nodes[a as usize].site == Site::Camp {
                for dr in [-1i8, 0, 1] {
                    for dc in [-1i8, 0, 1] {
                        if dr == 0 && dc == 0 {
                            continue;
                        }
                        let rr = row as i8 + dr;
                        let cc = col as i8 + dc;
                        if (0..6).contains(&rr) && (0..5).contains(&cc) {
                            link(road, a, id(rr as u8, cc as u8));
                        }
                    }
                }
            }
            if nodes[a as usize].rail {
                if col + 1 < 5 && nodes[id(row, col + 1) as usize].rail {
                    link(rail, a, id(row, col + 1));
                }
                if row + 1 < 6 && nodes[id(row + 1, col) as usize].rail {
                    link(rail, a, id(row + 1, col));
                }
            }
        }
    }
}

fn build_two() -> Board {
    let mut nodes = Vec::with_capacity(60);
    for r in 0..12u8 {
        for c in 0..5u8 {
            let (home, local) = if r <= 5 { (0u8, r) } else { (1u8, 11 - r) };
            let site = half_site(local, c);
            let mut rail = half_rail(local, c);
            // 山界只在 A/C/E 列连通，且这三列为铁路桥。
            if (r == 5 || r == 6) && (c == 0 || c == 2 || c == 4) {
                rail = true;
            }
            nodes.push(Node {
                x: c as i8,
                y: r as i8,
                site,
                rail,
                owner_home: Some(home),
                local_row: Some(local),
            });
        }
    }
    let n = nodes.len();
    let mut road = empty_adj(n);
    let mut rail = empty_adj(n);
    let sid = |r: u8, c: u8| -> u16 { (r as u16) * 5 + c as u16 };
    add_half_links(&mut road, &mut rail, |row, col| sid(row, col), &nodes);
    add_half_links(&mut road, &mut rail, |row, col| sid(11 - row, col), &nodes);
    for c in [0u8, 2, 4] {
        link(&mut road, sid(5, c), sid(6, c));
        link(&mut rail, sid(5, c), sid(6, c));
    }
    Board {
        four: false,
        nodes,
        road,
        rail,
    }
}

fn build_four() -> Board {
    // 17x17 十字：北 0..5，南 11..16，西 0..5，东 11..16，中心九宫 7..9。
    let mut index = [[None; 17]; 17];
    let mut nodes = Vec::with_capacity(129);

    let mut push = |nodes: &mut Vec<Node>, x: i8, y: i8, site: Site, rail: bool, home: Option<u8>, local: Option<u8>| {
        let id = nodes.len() as u16;
        index[y as usize][x as usize] = Some(id);
        nodes.push(Node {
            x,
            y,
            site,
            rail,
            owner_home: home,
            local_row: local,
        });
        id
    };

    // 北：底线在 y=0，前线 y=5，列 6..10。
    for row in 0..6u8 {
        for col in 0..5u8 {
            push(
                &mut nodes,
                (6 + col) as i8,
                row as i8,
                half_site(row, col),
                half_rail(row, col),
                Some(2),
                Some(row),
            );
        }
    }
    // 南：底线 y=16。
    for row in 0..6u8 {
        for col in 0..5u8 {
            push(
                &mut nodes,
                (6 + col) as i8,
                (16 - row) as i8,
                half_site(row, col),
                half_rail(row, col),
                Some(0),
                Some(row),
            );
        }
    }
    // 西：底线 x=0，列方向对应 local col。
    for row in 0..6u8 {
        for col in 0..5u8 {
            push(
                &mut nodes,
                row as i8,
                (6 + col) as i8,
                half_site(row, col),
                half_rail(row, col),
                Some(1),
                Some(row),
            );
        }
    }
    // 东：底线 x=16。
    for row in 0..6u8 {
        for col in 0..5u8 {
            push(
                &mut nodes,
                (16 - row) as i8,
                (6 + col) as i8,
                half_site(row, col),
                half_rail(row, col),
                Some(3),
                Some(row),
            );
        }
    }
    // 九宫
    for y in 7..10i8 {
        for x in 7..10i8 {
            push(&mut nodes, x, y, Site::Post, true, None, None);
        }
    }

    let n = nodes.len();
    let mut road = empty_adj(n);
    let mut rail_adj = empty_adj(n);
    let at = |x: i8, y: i8| index[y as usize][x as usize];

    let half_ids = |home: u8, row: u8, col: u8| -> u16 {
        match home {
            2 => at((6 + col) as i8, row as i8).unwrap(),
            0 => at((6 + col) as i8, (16 - row) as i8).unwrap(),
            1 => at(row as i8, (6 + col) as i8).unwrap(),
            _ => at((16 - row) as i8, (6 + col) as i8).unwrap(),
        }
    };
    for home in 0..4u8 {
        add_half_links(
            &mut road,
            &mut rail_adj,
            |row, col| half_ids(home, row, col),
            &nodes,
        );
    }

    // 九宫内部公路与铁路。
    for y in 7..10i8 {
        for x in 7..10i8 {
            let a = at(x, y).unwrap();
            if x < 9 {
                let b = at(x + 1, y).unwrap();
                link(&mut road, a, b);
                link(&mut rail_adj, a, b);
            }
            if y < 9 {
                let b = at(x, y + 1).unwrap();
                link(&mut road, a, b);
                link(&mut rail_adj, a, b);
            }
        }
    }

    // 各家前线中三路进入九宫。
    for col in 1..4u8 {
        let north = half_ids(2, 5, col);
        let south = half_ids(0, 5, col);
        let west = half_ids(1, 5, col);
        let east = half_ids(3, 5, col);
        let cn = at((6 + col) as i8, 7).unwrap();
        let cs = at((6 + col) as i8, 9).unwrap();
        let cw = at(7, (6 + col) as i8).unwrap();
        let ce = at(9, (6 + col) as i8).unwrap();
        for (a, b) in [(north, cn), (south, cs), (west, cw), (east, ce)] {
            link(&mut road, a, b);
            link(&mut rail_adj, a, b);
        }
    }

    // 相邻两家前线外角以弯道铁路相连。
    let curves = [
        (half_ids(2, 5, 0), half_ids(1, 5, 0)),
        (half_ids(2, 5, 4), half_ids(3, 5, 0)),
        (half_ids(0, 5, 0), half_ids(1, 5, 4)),
        (half_ids(0, 5, 4), half_ids(3, 5, 4)),
    ];
    for (a, b) in curves {
        link(&mut road, a, b);
        link(&mut rail_adj, a, b);
    }

    Board {
        four: true,
        nodes,
        road,
        rail: rail_adj,
    }
}

/// 默认合法阵型：按本方可布子格的稳定顺序给出 25 枚棋子。
pub fn default_formation() -> [u8; 25] {
    // 与 home_cells 排序后的格子一一对应。home_cells 按棋盘编号升序。
    // 这里给出兵种序列，布阵时再按格子约束重排。
    [
        1, 0, 4, 1, 1, // 底线：雷 旗 排 雷 雷，旗稍后放入大本营
        2, 3, 10, 3, 2, // 炸弹 工兵 军长 工兵 炸弹
        5, 9, 5, // 第 3 排非行营：连 师 连
        7, 8, 8, 7, // 第 4 排：团 旅 旅 团
        6, 11, 6, // 第 5 排非行营：营 司令 营
        3, 4, 5, 4, 9, // 前线：工 排 连 排 师
    ]
}

/// 把默认编制放到本方格子上，并修正军旗、地雷、炸弹位置。
pub fn place_default(board: &Board, side: u8) -> Vec<(u16, RankPlace)> {
    let mut cells = board.home_cells(side);
    cells.sort_unstable();
    let mut bag: Vec<u8> = ROSTER_BYTES.to_vec();
    let mut placed = vec![None; cells.len()];

    let hq = board.hq_cells(side);
    let flag_cell = hq[0];
    let flag_idx = cells.iter().position(|&c| c == flag_cell).unwrap();
    placed[flag_idx] = Some(Rank::Flag as u8);
    bag.retain(|&r| r != Rank::Flag as u8);

    // 地雷放入最后两排空位。
    let mut mines = 0;
    for (i, &cell) in cells.iter().enumerate() {
        if mines == 3 {
            break;
        }
        if placed[i].is_some() {
            continue;
        }
        if board.nodes[cell as usize].local_row.unwrap_or(9) <= 1 {
            placed[i] = Some(Rank::Mine as u8);
            mines += 1;
        }
    }
    bag.retain(|&r| r != Rank::Mine as u8);

    // 炸弹不放前线。
    let mut bombs = 0;
    for (i, &cell) in cells.iter().enumerate() {
        if bombs == 2 {
            break;
        }
        if placed[i].is_some() {
            continue;
        }
        let local = board.nodes[cell as usize].local_row.unwrap_or(0);
        if local != 5 && local >= 1 {
            placed[i] = Some(Rank::Bomb as u8);
            bombs += 1;
        }
    }
    bag.retain(|&r| r != Rank::Bomb as u8);

    let mut bi = 0;
    for slot in placed.iter_mut() {
        if slot.is_none() {
            *slot = Some(bag[bi]);
            bi += 1;
        }
    }
    let _ = default_formation();
    cells
        .into_iter()
        .zip(placed)
        .map(|(c, r)| (c, RankPlace(r.unwrap())))
        .collect()
}

#[derive(Clone, Copy)]
pub struct RankPlace(pub u8);

const ROSTER_BYTES: [u8; 25] = [
    11, 10, 9, 9, 8, 8, 7, 7, 6, 6, 5, 5, 5, 4, 4, 4, 3, 3, 3, 2, 2, 1, 1, 1, 0,
];

use crate::pieces::Rank;

/// 校验布阵。
pub fn valid_setup(board: &Board, side: u8, cells: &[(u16, u8)]) -> Result<(), &'static str> {
    if cells.len() != 25 {
        return Err("必须布满 25 枚棋子");
    }
    let mut seen_cell = [false; 160];
    let mut counts = [0u8; 12];
    let mut flag_hq = false;
    for &(cell, rank) in cells {
        if cell as usize >= board.len() || seen_cell[cell as usize] {
            return Err("布阵格子重复或越界");
        }
        seen_cell[cell as usize] = true;
        let node = board.nodes[cell as usize];
        if node.owner_home != Some(side) || node.site == Site::Camp {
            return Err("只能在本方兵站和大本营布阵，行营必须留空");
        }
        let Some(kind) = Rank::from_u8(rank) else {
            return Err("未知兵种");
        };
        counts[rank as usize] += 1;
        let local = node.local_row.unwrap_or(9);
        match kind {
            Rank::Flag => {
                if node.site != Site::Hq {
                    return Err("军旗必须放在大本营");
                }
                flag_hq = true;
            }
            Rank::Mine => {
                if local > 1 {
                    return Err("地雷只能放在最后两排");
                }
            }
            Rank::Bomb => {
                if local == 5 {
                    return Err("炸弹不能放在第一排");
                }
            }
            _ => {}
        }
    }
    if !flag_hq {
        return Err("军旗必须放在大本营");
    }
    let expect = [1, 3, 2, 3, 3, 3, 2, 2, 2, 2, 1, 1];
    if counts != expect {
        return Err("棋子数量与编制不符");
    }
    Ok(())
}
