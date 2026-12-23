//! 军棋兵种、编制与碰子裁决。

/// 兵种编码。数字越小不代表越大，比较时单独处理特殊子。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Rank {
    Flag = 0,
    Mine = 1,
    Bomb = 2,
    Engineer = 3,
    Platoon = 4,
    Company = 5,
    Battalion = 6,
    Regiment = 7,
    Brigade = 8,
    Division = 9,
    Army = 10,
    Commander = 11,
}

impl Rank {
    pub const ALL: [Rank; 12] = [
        Rank::Flag,
        Rank::Mine,
        Rank::Bomb,
        Rank::Engineer,
        Rank::Platoon,
        Rank::Company,
        Rank::Battalion,
        Rank::Regiment,
        Rank::Brigade,
        Rank::Division,
        Rank::Army,
        Rank::Commander,
    ];

    pub fn from_u8(v: u8) -> Option<Self> {
        Self::ALL.get(v as usize).copied()
    }

    pub fn key(self) -> &'static str {
        match self {
            Rank::Flag => "flag",
            Rank::Mine => "mine",
            Rank::Bomb => "bomb",
            Rank::Engineer => "eng",
            Rank::Platoon => "plt",
            Rank::Company => "cmp",
            Rank::Battalion => "btn",
            Rank::Regiment => "reg",
            Rank::Brigade => "brg",
            Rank::Division => "div",
            Rank::Army => "army",
            Rank::Commander => "cmd",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Rank::Flag => "军旗",
            Rank::Mine => "地雷",
            Rank::Bomb => "炸弹",
            Rank::Engineer => "工兵",
            Rank::Platoon => "排长",
            Rank::Company => "连长",
            Rank::Battalion => "营长",
            Rank::Regiment => "团长",
            Rank::Brigade => "旅长",
            Rank::Division => "师长",
            Rank::Army => "军长",
            Rank::Commander => "司令",
        }
    }

    pub fn movable(self) -> bool {
        !matches!(self, Rank::Flag | Rank::Mine)
    }

    /// 普通军衔，工兵最低、司令最高。特殊子返回 None。
    pub fn grade(self) -> Option<u8> {
        match self {
            Rank::Engineer => Some(1),
            Rank::Platoon => Some(2),
            Rank::Company => Some(3),
            Rank::Battalion => Some(4),
            Rank::Regiment => Some(5),
            Rank::Brigade => Some(6),
            Rank::Division => Some(7),
            Rank::Army => Some(8),
            Rank::Commander => Some(9),
            _ => None,
        }
    }
}

/// 碰子结果：攻方存活、守方存活、同尽。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Clash {
    AttackerWins,
    DefenderWins,
    BothDie,
}

/// 按标准陆战棋碰子表裁决。
pub fn clash(attacker: Rank, defender: Rank) -> Clash {
    if attacker == Rank::Bomb || defender == Rank::Bomb {
        return Clash::BothDie;
    }
    if defender == Rank::Flag {
        return Clash::AttackerWins;
    }
    if defender == Rank::Mine {
        return if attacker == Rank::Engineer {
            Clash::AttackerWins
        } else {
            Clash::DefenderWins
        };
    }
    if attacker == Rank::Mine || attacker == Rank::Flag {
        return Clash::DefenderWins;
    }
    match (attacker.grade(), defender.grade()) {
        (Some(a), Some(b)) if a > b => Clash::AttackerWins,
        (Some(a), Some(b)) if a < b => Clash::DefenderWins,
        (Some(_), Some(_)) => Clash::BothDie,
        _ => Clash::DefenderWins,
    }
}

pub fn side_key(side: u8, four: bool) -> &'static str {
    if four {
        match side {
            0 => "red",
            1 => "green",
            2 => "blue",
            _ => "gold",
        }
    } else if side == 0 {
        "red"
    } else {
        "blue"
    }
}

pub fn side_name(side: u8, four: bool) -> &'static str {
    if four {
        match side {
            0 => "南·红军",
            1 => "西·绿军",
            2 => "北·蓝军",
            _ => "东·金军",
        }
    } else if side == 0 {
        "红军"
    } else {
        "蓝军"
    }
}
