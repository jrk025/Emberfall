//! The townspeople's menus: talking, buying, selling, repairing,
//! recharging and identifying, laid out like the original's store screens.
//! See "Text boxes and stores" in `docs/mechanics/ui.md`.

use d1_core::bounty::Bounty;
use d1_core::character::Character;
use d1_core::difficulty::Difficulty;
use d1_core::inventory::BELT_SIZE;
use d1_core::item::{Item, Quality};
use d1_core::item_data::Misc;
use d1_core::quest::Quests;
use d1_core::rng::Rng;
use d1_core::shop::{self, Buyer, IDENTIFY_COST, Place, ShopError, Shops, Stock, WIRT_LOOK_COST};
use d1_core::talk::Townsperson;
use d1_core::world::PIT_LEVEL;
use d1_core::{lucky, rest};
use d1_render::{Shade, SpriteBatch};

use crate::font::{Font, TextColor};
use crate::item_text::{quality_color, store_lines};
use crate::motion::Fade;
use crate::text_box::BoxArt;

/// Rows of text: the first one's top in the view and their height.
const ROWS_TOP: f32 = 32.0;
const ROW: f32 = 12.0;
/// Left edge and width of the text in the wide and the narrow box.
const WIDE_TEXT: (f32, f32) = (32.0, 575.0);
const NARROW_TEXT: (f32, f32) = (352.0, 255.0);
/// Lists leave this much room for the scroll bar.
const BAR_ROOM: f32 = 9.0;
/// The scroll bar: its left edge, and the rows of its two arrows.
const BAR_LEFT: f32 = 601.0;
const BAR_ROWS: (usize, usize) = (4, 20);
/// Right end of what can be clicked.
const CLICK_RIGHT: f32 = 616.0;

/// A list shows four items, four rows apart, from this row.
const FIRST_ITEM: usize = 5;
const ITEM_ROWS: usize = 4;
const ITEMS_SHOWN: usize = 4;
/// "Repair all" and "identify all" stand in the middle of the title line.
const ALL_ROW: usize = 1;
/// Row of the button that leads back; it sits half a row lower.
const BACK_ROW: usize = 22;

/// Pictures of the scroll bar.
const DOWN: usize = 8;
const UP: usize = 9;
const DOWN_PRESSED: usize = 10;
const UP_PRESSED: usize = 11;
const KNOB: usize = 12;
const TRACK: usize = 13;

/// How long the box takes to fade in or out, and a new page to fade in.
const OPENING: f32 = 0.18;
const TURNING: f32 = 0.12;

/// Whose menu it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Keeper {
    /// Griswold.
    Smith,
    /// Adria.
    Witch,
    /// Pepin.
    Healer,
    /// Cain (identifies).
    Elder,
    /// Wirt.
    Boy,
    /// Ogden (only talks).
    Tavern,
    /// Gillian (only talks).
    Barmaid,
    /// Farnham (only talks).
    Drunk,
    /// The zombie in the graveyard (leads into the pit).
    Grave,
}

impl Keeper {
    /// The menu of a townsperson, if they have one.
    pub fn of(who: Townsperson) -> Option<Keeper> {
        Some(match who {
            Townsperson::Griswold => Keeper::Smith,
            Townsperson::Adria => Keeper::Witch,
            Townsperson::Pepin => Keeper::Healer,
            Townsperson::Cain => Keeper::Elder,
            Townsperson::Wirt => Keeper::Boy,
            Townsperson::Ogden => Keeper::Tavern,
            Townsperson::Gillian => Keeper::Barmaid,
            Townsperson::Farnham => Keeper::Drunk,
            Townsperson::GraveKeeper => Keeper::Grave,
            Townsperson::WoundedMan | Townsperson::Cow | Townsperson::Lester => return None,
        })
    }

    /// Who it is.
    fn person(self) -> Townsperson {
        match self {
            Keeper::Smith => Townsperson::Griswold,
            Keeper::Witch => Townsperson::Adria,
            Keeper::Healer => Townsperson::Pepin,
            Keeper::Elder => Townsperson::Cain,
            Keeper::Boy => Townsperson::Wirt,
            Keeper::Tavern => Townsperson::Ogden,
            Keeper::Barmaid => Townsperson::Gillian,
            Keeper::Drunk => Townsperson::Farnham,
            Keeper::Grave => Townsperson::GraveKeeper,
        }
    }

    /// The lines over their first screen.
    fn titles(self) -> &'static [&'static str] {
        match self {
            Keeper::Smith => &["GRISWOLD'S", "SMITHY"],
            Keeper::Witch => &["ADRIA THE WITCH"],
            Keeper::Healer => &["PEPIN'S", "HOUSE OF HEALING"],
            Keeper::Elder => &["CAIN THE ELDER"],
            Keeper::Boy => &["WIRT"],
            Keeper::Tavern => &["THE TAVERN OF", "THE RISING SUN"],
            Keeper::Barmaid => &["GILLIAN"],
            Keeper::Drunk => &["FARNHAM"],
            Keeper::Grave => &["THE GRAVE KEEPER"],
        }
    }
}

/// What a key or click did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StoreEvent {
    /// Nothing.
    Nothing,
    /// Another line is marked.
    Moved,
    /// A line was chosen.
    Chosen,
    /// The hero leaves: close the menu.
    Leave,
    /// The townsperson says this line (see `d1_core::speech`).
    Say(&'static str),
    /// The hero goes down into the pit, its monsters as strong as on this
    /// difficulty.
    EnterPit(Difficulty),
    /// A lucky box was opened.
    BoxOpened,
    /// Cain paid this much gold for a bounty.
    Paid(u32),
    /// The hero rests at Ogden's: close the menu, the night goes by.
    Rested,
}

/// Keys the menus use.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StoreKey {
    /// Up one line.
    Up,
    /// Down one line.
    Down,
    /// Up one page.
    PageUp,
    /// Down one page.
    PageDown,
    /// Choose the marked line.
    Enter,
    /// Back.
    Escape,
}

/// What the menus show and change.
pub struct Town<'a> {
    /// What's for sale.
    pub shops: &'a mut Shops,
    /// The customer.
    pub hero: &'a mut Character,
    /// What the hero can ask about.
    pub quests: &'a Quests,
    /// For picking gossip.
    pub rng: &'a mut Rng,
    /// A classic game: the menus are those of the original.
    pub classic: bool,
}

/// The same, read-only.
#[derive(Clone, Copy)]
pub struct TownView<'a> {
    /// What's for sale.
    pub shops: &'a Shops,
    /// The customer.
    pub hero: &'a Character,
    /// What the hero can ask about.
    pub quests: &'a Quests,
    /// A classic game: the menus are those of the original.
    pub classic: bool,
}

impl Town<'_> {
    /// The town as it is now.
    pub fn view(&self) -> TownView<'_> {
        TownView {
            shops: self.shops,
            hero: self.hero,
            quests: self.quests,
            classic: self.classic,
        }
    }
}

/// Which screen is open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Screen {
    Main,
    Buy(Stock),
    Sell(Buyer),
    Repair,
    Recharge,
    Identify,
    /// What the hero can ask about.
    Talk,
    /// The pit's difficulties (the grave keeper).
    Pit,
    /// Cain's bounty.
    Bounty,
    /// Wirt's lucky box.
    Lucky,
    /// A night at Ogden's.
    Rest,
}

/// Something the hero pays or gets paid for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Deal {
    Buy(Stock, usize),
    Sell(Buyer, Place),
    Repair(Place),
    Recharge(Place),
    Identify(Place),
    /// Everything on the list at once.
    RepairAll,
    IdentifyAll,
}

impl Deal {
    /// The item and its price.
    fn item(self, town: TownView<'_>) -> Option<(&Item, i32)> {
        let TownView { shops, hero, .. } = town;
        let place = match self {
            Deal::Buy(stock, index) => {
                let item = *shops.items(stock).get(index)?;
                return Some((item, shop::buy_price(stock, item)));
            }
            Deal::Sell(_, place)
            | Deal::Repair(place)
            | Deal::Recharge(place)
            | Deal::Identify(place) => place,
            Deal::RepairAll | Deal::IdentifyAll => return None,
        };
        let item = shop::item_at(hero, place)?;
        let price = match self {
            Deal::Repair(_) => shop::repair_cost(item)?,
            Deal::Recharge(_) => shop::recharge_cost(item)?,
            Deal::Identify(_) => IDENTIFY_COST,
            _ => shop::sell_price(item),
        };
        Some((item, price))
    }

    /// Makes the deal. Returns where an identified item is now.
    fn make(self, shops: &mut Shops, hero: &mut Character) -> Result<Option<Place>, ShopError> {
        match self {
            Deal::Buy(stock, index) => shops.buy(stock, index, hero),
            Deal::Sell(buyer, place) => shop::sell(hero, place, buyer).map(|_| ()),
            Deal::Repair(place) => shop::repair(hero, place),
            Deal::Recharge(place) => shop::recharge(hero, place),
            Deal::Identify(place) => return shop::identify(hero, place).map(Some),
            Deal::RepairAll => all(hero, |i| shop::repair_cost(i).is_some(), shop::repair),
            Deal::IdentifyAll => all(hero, shop::needs_identifying, |hero, place| {
                shop::identify(hero, place).map(|_| ())
            }),
        }
        .map(|()| None)
    }

    fn question(self) -> &'static str {
        match self {
            Deal::Buy(Stock::Wirt, _) => "SO, WILL YOU TAKE IT?",
            Deal::Buy(..) => "BUY THIS ITEM?",
            Deal::Sell(..) => "SELL THIS ITEM?",
            Deal::Repair(_) => "REPAIR THIS ITEM?",
            Deal::Recharge(_) => "RECHARGE THIS ITEM?",
            Deal::Identify(_) => "IDENTIFY THIS ITEM?",
            Deal::RepairAll => "REPAIR THEM ALL?",
            Deal::IdentifyAll => "IDENTIFY THEM ALL?",
        }
    }
}

/// Does `job` to all of the hero's items that need it, or to none if it
/// fails for one.
fn all(
    hero: &mut Character,
    needs: impl Fn(&Item) -> bool,
    job: impl Fn(&mut Character, Place) -> Result<(), ShopError>,
) -> Result<(), ShopError> {
    let mut after = hero.clone();
    // Paying can move items in the pack, so each one is looked up anew.
    loop {
        let next = places(&after, true, &needs).next();
        let Some(place) = next else { break };
        job(&mut after, place)?;
    }
    *hero = after;
    Ok(())
}

/// A message shown over the screen for a moment.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Over {
    /// Why a deal can't be made.
    Message(&'static str),
    /// "Are you sure?"
    Confirm(Deal),
    /// What Cain found out about the item here.
    Identified(Place),
}

/// What a line does when chosen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Choice {
    Open(Screen),
    /// Pay Wirt to see his item.
    LookAtWirt,
    Offer(Deal),
    /// Yes to the question.
    Agree(Deal),
    /// Ask about a quest: their line about it.
    Topic(&'static str),
    Gossip,
    /// Into the pit on this difficulty.
    EnterPit(Difficulty),
    /// Take the bounty on offer.
    TakeBounty,
    /// Take the reward of the bounty done.
    ClaimBounty,
    /// Give up the bounty.
    DropBounty,
    /// Buy one of Wirt's lucky boxes.
    BuyBox,
    /// Rest for the night at Ogden's.
    Rest,
    Back,
}

/// Where a line's text goes.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Align {
    Center,
    /// This far from the left edge; a price as far from the right one.
    Left(f32),
    Right(f32),
}

/// One line of text.
#[derive(Debug, Clone, PartialEq)]
struct Line {
    row: usize,
    text: String,
    align: Align,
    price: Option<i32>,
    color: TextColor,
    choice: Option<Choice>,
}

impl Line {
    fn new(row: usize, text: impl Into<String>, align: Align, color: TextColor) -> Line {
        Line {
            row,
            text: text.into(),
            align,
            price: None,
            color,
            choice: None,
        }
    }

    /// Top of the line in the view.
    fn top(&self) -> f32 {
        let lower = if self.row == BACK_ROW { 6.0 } else { 0.0 };
        ROWS_TOP + ROW * self.row as f32 + lower
    }
}

/// Everything a screen shows.
#[derive(Debug, Default)]
struct Page {
    /// In the wide box (the narrow one otherwise).
    wide: bool,
    /// Rows with a line across the box.
    dividers: Vec<usize>,
    lines: Vec<Line>,
    /// For a list with a scroll bar: how many items it has.
    list: Option<usize>,
}

impl Page {
    fn text(&mut self, row: usize, text: impl Into<String>) {
        let line = Line::new(row, text, Align::Center, TextColor::Gold);
        self.lines.push(line);
    }

    fn option(&mut self, row: usize, text: impl Into<String>, choice: Choice) {
        let color = match choice {
            Choice::Open(Screen::Talk) | Choice::Gossip => TextColor::Blue,
            _ => TextColor::White,
        };
        let line = Line::new(row, text, Align::Center, color);
        self.lines.push(Line {
            choice: Some(choice),
            ..line
        });
    }

    /// A list's title line, with the hero's gold at its right end.
    fn header(&mut self, title: &str, hero: &Character) {
        self.wide = true;
        let gold = format!("YOUR GOLD: {}", hero.inventory.gold());
        for (text, align) in [
            (title.to_string(), Align::Left(20.0)),
            (gold, Align::Right(28.0)),
        ] {
            self.lines.push(Line::new(1, text, align, TextColor::Gold));
        }
        self.dividers.push(3);
    }

    /// An item: its name and price on `row`, the rest below. Choosing it
    /// offers `deal`.
    fn item(&mut self, row: usize, (item, price): (&Item, i32), usable: bool, deal: Option<Deal>) {
        let color = if usable {
            quality_color(item)
        } else {
            TextColor::Red
        };
        let name = item.shown_name().to_uppercase();
        self.lines.push(Line {
            price: (price > 0).then_some(price),
            choice: deal.map(Choice::Offer),
            ..Line::new(row, name, Align::Left(20.0), color)
        });
        for (i, text) in store_lines(item).into_iter().enumerate() {
            let line = Line::new(row + 1 + i, text, Align::Left(40.0), color);
            self.lines.push(line);
        }
    }

    fn back(&mut self, text: &str) {
        self.dividers.push(BACK_ROW - 1);
        self.option(BACK_ROW, text, Choice::Back);
    }

    /// What choosing `row` does.
    fn choice(&self, row: usize) -> Option<Choice> {
        let mut on_row = self.lines.iter().filter(|line| line.row == row);
        on_row.find_map(|line| line.choice)
    }

    /// The rows the keys can reach. A list's way back is only for the
    /// mouse and Esc.
    fn stops(&self) -> Vec<usize> {
        let reachable =
            |line: &&Line| line.choice.is_some() && (self.list.is_none() || line.row != BACK_ROW);
        let lines = self.lines.iter().filter(reachable);
        lines.map(|line| line.row).collect()
    }
}

/// An open menu.
#[derive(Debug, Clone)]
pub struct Store {
    keeper: Keeper,
    screen: Screen,
    over: Option<Over>,
    /// The marked row.
    marked: usize,
    /// The first item shown of a list.
    first: usize,
    /// The marked row of the screen below [`Store::over`].
    marked_below: usize,
    /// Where the mouse was last: only when it moves does it mark lines.
    mouse: Option<(f32, f32)>,
    /// How much of the box and of its page can be seen already.
    opened: Fade,
    turned: Fade,
}

impl Store {
    /// Opens `keeper`'s menu at its first screen.
    pub fn new(keeper: Keeper, town: TownView<'_>) -> Store {
        let mut store = Store {
            keeper,
            screen: Screen::Main,
            over: None,
            marked: 0,
            first: 0,
            marked_below: 0,
            mouse: None,
            opened: Fade::default(),
            turned: Fade::full(),
        };
        store.fix(town);
        store
    }

    /// The deals on offer on this screen.
    fn deals(&self, town: TownView<'_>) -> Vec<Deal> {
        let hero = town.hero;
        match self.screen {
            Screen::Main | Screen::Talk | Screen::Pit | Screen::Bounty => Vec::new(),
            Screen::Lucky | Screen::Rest => Vec::new(),
            Screen::Buy(stock) => {
                let items = town.shops.items(stock);
                // The game's rule: no potions for sale.
                let dry = town.quests.rules.no_potions;
                (0..items.len())
                    .filter(|&i| !(dry && is_potion(items[i])))
                    .map(|i| Deal::Buy(stock, i))
                    .collect()
            }
            Screen::Sell(buyer) => places(hero, false, |i| shop::buys(buyer, i))
                .map(|p| Deal::Sell(buyer, p))
                .collect(),
            Screen::Repair => places(hero, true, |i| shop::repair_cost(i).is_some())
                .map(Deal::Repair)
                .collect(),
            Screen::Recharge => places(hero, true, |i| shop::recharge_cost(i).is_some())
                .map(Deal::Recharge)
                .collect(),
            Screen::Identify => places(hero, true, shop::needs_identifying)
                .map(Deal::Identify)
                .collect(),
        }
    }

    /// Doing everything on this list at once, how many items that is and
    /// what it costs.
    fn all_deal(&self, town: TownView<'_>) -> Option<(Deal, usize, i32)> {
        let deal = match self.screen {
            _ if town.classic => return None,
            Screen::Repair => Deal::RepairAll,
            Screen::Identify => Deal::IdentifyAll,
            _ => return None,
        };
        let deals = self.deals(town);
        let cost = deals.iter().filter_map(|d| d.item(town)).map(|(_, c)| c);
        (deals.len() > 1).then(|| (deal, deals.len(), cost.sum()))
    }

    /// What the menu shows now.
    fn page(&self, town: TownView<'_>) -> Page {
        let mut page = Page::default();
        let item = |page: &mut Page, row: usize, deal: Deal, offered: bool| {
            if let Some(found) = deal.item(town) {
                let usable = town.hero.can_use(found.0);
                page.item(row, found, usable, offered.then_some(deal));
            }
        };
        if let Some(over) = self.over {
            let title = match over {
                Over::Identified(_) => "",
                _ => self.title(town),
            };
            page.header(title, town.hero);
            match over {
                Over::Message(text) => page.option(14, text, Choice::Back),
                Over::Confirm(deal) => {
                    item(&mut page, 8, deal, false);
                    if let Some((all, count, cost)) = self.all_deal(town)
                        && all == deal
                    {
                        page.text(10, format!("{count} ITEMS FOR {cost} GOLD"));
                    }
                    let question = Line::new(15, deal.question(), Align::Center, TextColor::White);
                    page.lines.push(question);
                    page.option(18, "YES", Choice::Agree(deal));
                    page.option(20, "NO", Choice::Back);
                }
                Over::Identified(place) => {
                    page.text(7, "SO THAT IS WHAT IT IS:");
                    if let Some(found) = shop::item_at(town.hero, place) {
                        page.item(11, (found, 0), town.hero.can_use(found), None);
                    }
                    page.option(18, "DONE", Choice::Back);
                }
            }
            return page;
        }
        match self.screen {
            Screen::Main => self.main_page(&mut page, town),
            Screen::Talk => self.talk_page(&mut page, town),
            Screen::Pit => pit_page(&mut page),
            Screen::Bounty => bounty_page(&mut page, town.hero),
            Screen::Lucky => lucky_page(&mut page, town.hero),
            Screen::Rest => rest_page(&mut page, town.hero),
            Screen::Buy(Stock::Wirt) => {
                page.header(self.title(town), town.hero);
                item(&mut page, 10, Deal::Buy(Stock::Wirt, 0), true);
                page.back("LEAVE");
            }
            _ => {
                let deals = self.deals(town);
                page.header(self.title(town), town.hero);
                if let Some((deal, _, cost)) = self.all_deal(town) {
                    let what = if deal == Deal::RepairAll {
                        "REPAIR ALL"
                    } else {
                        "IDENTIFY ALL"
                    };
                    page.option(ALL_ROW, format!("{what}: {cost}"), Choice::Offer(deal));
                }
                for (i, &deal) in deals.iter().skip(self.first).take(ITEMS_SHOWN).enumerate() {
                    item(&mut page, FIRST_ITEM + ITEM_ROWS * i, deal, true);
                }
                page.back("BACK");
                page.list = (!deals.is_empty()).then_some(deals.len());
            }
        }
        page
    }

    /// The title of a list.
    fn title(&self, town: TownView<'_>) -> &'static str {
        let empty = self.deals(town).is_empty();
        match self.screen {
            Screen::Main | Screen::Talk | Screen::Pit | Screen::Bounty => "",
            Screen::Lucky | Screen::Rest => "",
            Screen::Buy(Stock::Premium) => "MY FINEST GOODS:",
            Screen::Buy(Stock::Wirt) => "THIS IS WHAT I HAVE:",
            Screen::Buy(_) => "TODAY'S GOODS:",
            Screen::Sell(_) if empty => "NOTHING I COULD USE.",
            Screen::Sell(_) => "WHAT WILL YOU SELL?",
            Screen::Repair if empty => "NOTHING IS DAMAGED.",
            Screen::Repair => "WHAT SHALL I REPAIR?",
            Screen::Recharge if empty => "NO STAFF NEEDS CHARGES.",
            Screen::Recharge => "WHAT SHALL I RECHARGE?",
            Screen::Identify if empty => "NOTHING IS UNKNOWN.",
            Screen::Identify => "WHAT SHALL I IDENTIFY?",
        }
    }

    fn main_page(&self, page: &mut Page, town: TownView<'_>) {
        let titles = self.keeper.titles();
        let first = if titles.len() > 1 { 1 } else { 2 };
        for (i, title) in titles.iter().enumerate() {
            page.text(first + 2 * i, *title);
        }
        page.dividers.push(5);
        if self.keeper == Keeper::Grave {
            // The rules are long: the wide box holds them.
            page.wide = true;
            page.text(8, "WAVES OF THE DEAD WAIT BELOW.");
            page.text(10, "YOU GET HALF OF WHAT THEY DROP,");
            page.text(12, "AND NOTHING IS SAVED DOWN THERE.");
            if town.hero.level < PIT_LEVEL {
                page.text(16, format!("COME BACK AT LEVEL {PIT_LEVEL}."));
            } else {
                page.option(16, "ENTER THE PIT", Choice::Open(Screen::Pit));
            }
            page.option(20, "LEAVE", Choice::Back);
            return;
        }
        let buy = |stock| Choice::Open(Screen::Buy(stock));
        let wirt_sells = self.keeper == Keeper::Boy && town.shops.wirt.is_some();
        let options: &[(usize, &str, Choice)] = match self.keeper {
            Keeper::Smith => &[
                (12, "BUY BASIC ITEMS", buy(Stock::Smith)),
                (14, "BUY PREMIUM ITEMS", buy(Stock::Premium)),
                (16, "SELL ITEMS", Choice::Open(Screen::Sell(Buyer::Smith))),
                (18, "REPAIR ITEMS", Choice::Open(Screen::Repair)),
                (20, "LEAVE", Choice::Back),
            ],
            Keeper::Witch => &[
                (14, "BUY ITEMS", buy(Stock::Witch)),
                (16, "SELL ITEMS", Choice::Open(Screen::Sell(Buyer::Witch))),
                (18, "RECHARGE STAVES", Choice::Open(Screen::Recharge)),
                (20, "LEAVE", Choice::Back),
            ],
            Keeper::Healer => &[
                (14, "BUY ITEMS", buy(Stock::Healer)),
                (16, "BUY FROM ADRIA", buy(Stock::Witch)),
                (18, "LEAVE", Choice::Back),
            ],
            Keeper::Elder => &[
                (14, "IDENTIFY ITEMS", Choice::Open(Screen::Identify)),
                (16, "BOUNTIES", Choice::Open(Screen::Bounty)),
                (18, "LEAVE", Choice::Back),
            ],
            Keeper::Boy if wirt_sells => &[
                (16, "LUCKY BOX", Choice::Open(Screen::Lucky)),
                (18, "LET ME SEE IT", Choice::LookAtWirt),
                (20, "LEAVE", Choice::Back),
            ],
            Keeper::Boy => &[
                (16, "LUCKY BOX", Choice::Open(Screen::Lucky)),
                (18, "LEAVE", Choice::Back),
            ],
            Keeper::Tavern => &[
                (16, "REST FOR THE NIGHT", Choice::Open(Screen::Rest)),
                (18, "LEAVE", Choice::Back),
            ],
            _ => &[(18, "LEAVE", Choice::Back)],
        };
        let talk_row = match self.keeper {
            Keeper::Smith => 10,
            Keeper::Boy if wirt_sells => {
                page.text(12, "ONE SPECIAL ITEM FOR SALE.");
                let cost = format!("SHOWING IT TO YOU COSTS {WIRT_LOOK_COST} GOLD.");
                page.text(14, cost);
                8
            }
            _ => 12,
        };
        if self.keeper != Keeper::Boy {
            page.text(talk_row - 3, "WHAT WOULD YOU LIKE TO DO?");
        }
        let name = self.keeper.person().first_name().to_uppercase();
        let talk = Choice::Open(Screen::Talk);
        page.option(talk_row, format!("TALK TO {name}"), talk);
        let ours = |choice| match choice {
            Choice::Open(Screen::Bounty | Screen::Lucky | Screen::Rest) => true,
            Choice::Open(Screen::Buy(Stock::Witch)) => self.keeper == Keeper::Healer,
            _ => false,
        };
        for &(row, text, choice) in options {
            if !(town.classic && ours(choice)) {
                page.option(row, text, choice);
            }
        }
    }

    fn talk_page(&self, page: &mut Page, town: TownView<'_>) {
        let person = self.keeper.person();
        let name = person.first_name().to_uppercase();
        page.text(2, format!("TALK TO {name}"));
        page.dividers.push(5);
        let topics = person.topics(town.quests);
        // Many topics move closer together.
        let (first, step) = if topics.len() > 6 {
            ((14 - topics.len() / 2).max(8), 1)
        } else {
            (15 - topics.len(), 2)
        };
        page.option(first - 2, "GOSSIP", Choice::Gossip);
        for (i, (quest, said)) in topics.into_iter().enumerate() {
            let name = quest.data().name.to_uppercase();
            page.option(first + step * i, name, Choice::Topic(said));
        }
        page.option(BACK_ROW, "BACK", Choice::Back);
    }

    /// Keeps the list's start and the marked row on something that is
    /// there: the marked row, or else the next one above it.
    fn fix(&mut self, town: TownView<'_>) {
        let last = self.deals(town).len().saturating_sub(ITEMS_SHOWN);
        self.first = self.first.min(last);
        let stops = self.page(town).stops();
        let above = stops.iter().rev().find(|&&row| row <= self.marked);
        self.marked = above.or(stops.first()).copied().unwrap_or(BACK_ROW);
    }

    /// A key went down.
    pub fn key(&mut self, key: StoreKey, town: &mut Town<'_>) -> StoreEvent {
        match key {
            StoreKey::Enter => return self.choose(self.marked, town),
            StoreKey::Escape => return self.back(town),
            _ => {}
        }
        let page = self.page(town.view());
        let stops = page.stops();
        let at = stops.iter().position(|&row| row == self.marked);
        let (Some(at), Some(end)) = (at, stops.len().checked_sub(1)) else {
            return StoreEvent::Nothing;
        };
        let last_first = page.list.unwrap_or(0).saturating_sub(ITEMS_SHOWN);
        let is_list = page.list.is_some();
        // Items above the first one shown come before "repair all".
        let at_top = at == 0 || (self.marked == FIRST_ITEM && self.first > 0);
        match key {
            // At its ends a list scrolls; a menu goes around.
            StoreKey::Up if is_list && at_top => self.first = self.first.saturating_sub(1),
            StoreKey::Down if is_list && at == end => {
                self.first = (self.first + 1).min(last_first);
            }
            StoreKey::Up => self.marked = stops[at.checked_sub(1).unwrap_or(end)],
            StoreKey::Down => self.marked = stops[(at + 1) % stops.len()],
            StoreKey::PageUp if is_list && at_top => {
                self.first = self.first.saturating_sub(ITEMS_SHOWN);
            }
            StoreKey::PageDown if is_list && at == end => {
                self.first = (self.first + ITEMS_SHOWN).min(last_first);
            }
            StoreKey::PageUp if is_list => self.marked = stops[0],
            StoreKey::PageDown if is_list => self.marked = stops[end],
            _ => return StoreEvent::Nothing,
        }
        StoreEvent::Moved
    }

    /// The scroll bar's arrow at `point`, when the view has its corner at
    /// `view`.
    pub fn arrow_at(
        &self,
        point: (f32, f32),
        view: [f32; 2],
        town: TownView<'_>,
    ) -> Option<StoreKey> {
        self.page(town).list?;
        let (x, y) = (point.0 - view[0], point.1 - view[1] - ROWS_TOP);
        if !(BAR_LEFT..CLICK_RIGHT).contains(&x) || y < 0.0 {
            return None;
        }
        match (y / ROW) as usize {
            row if row == BAR_ROWS.0 => Some(StoreKey::Up),
            row if row == BAR_ROWS.1 => Some(StoreKey::Down),
            _ => None,
        }
    }

    /// A click at `point`: on a line (or the lines below an item's name)
    /// it chooses, on the scroll bar's arrows it moves.
    pub fn click(&mut self, point: (f32, f32), view: [f32; 2], town: &mut Town<'_>) -> StoreEvent {
        if let Some(key) = self.arrow_at(point, view, town.view()) {
            return self.key(key, town);
        }
        let hit = self.row_at(point, view, town.view());
        hit.map_or(StoreEvent::Nothing, |row| self.choose(row, town))
    }

    /// Like [`Store::click`], but an item clicked to be sold is sold
    /// without asking.
    pub fn quick_click(
        &mut self,
        point: (f32, f32),
        view: [f32; 2],
        town: &mut Town<'_>,
    ) -> StoreEvent {
        let asked = self.over.is_some();
        let event = self.click(point, view, town);
        if let Some(Over::Confirm(deal @ Deal::Sell(..))) = self.over
            && !asked
        {
            self.agree(deal, town);
        }
        event
    }

    /// The mouse is at `point`: it marks the line it has moved to.
    pub fn point(&mut self, point: (f32, f32), view: [f32; 2], town: TownView<'_>) {
        if self.mouse == Some(point) {
            return;
        }
        let moved = self.mouse.replace(point).is_some();
        if let Some(row) = self.row_at(point, view, town).filter(|_| moved) {
            self.marked = row;
        }
    }

    /// Advances the animations by `seconds`. The box fades in if `open`, or
    /// out (closed, or hidden behind a speech box).
    pub fn animate(&mut self, seconds: f32, open: bool) {
        self.opened.step(open, OPENING, seconds);
        self.turned.step(true, TURNING, seconds);
    }

    /// True if nothing of the box can be seen.
    pub fn is_gone(&self) -> bool {
        self.opened.shown() == 0.0
    }

    /// The row with a choice at `point`.
    fn row_at(&self, point: (f32, f32), view: [f32; 2], town: TownView<'_>) -> Option<usize> {
        let page = self.page(town);
        let (x, y) = (point.0 - view[0], point.1 - view[1] - ROWS_TOP);
        let (left, _) = if page.wide { WIDE_TEXT } else { NARROW_TEXT };
        let right = if page.list.is_some() {
            BAR_LEFT
        } else {
            CLICK_RIGHT
        };
        // The button that leads back reaches a row further down.
        if !(left - 8.0..right).contains(&x) || !(0.0..ROW * 24.0).contains(&y) {
            return None;
        }
        let row = ((y / ROW) as usize).min(BACK_ROW);
        let on_items = page.wide && self.over.is_none() && row < BACK_ROW - 1;
        let reach = if on_items { ITEM_ROWS - 1 } else { 1 };
        (0..reach)
            .filter_map(|up| row.checked_sub(up))
            .find(|&row| page.choice(row).is_some())
    }

    /// The item on sale that is marked now, or that the hero is asked about.
    pub fn marked_goods<'a>(&self, town: TownView<'a>) -> Option<&'a Item> {
        match self.page(town).choice(self.marked)? {
            Choice::Offer(deal @ Deal::Buy(..)) | Choice::Agree(deal @ Deal::Buy(..)) => {
                deal.item(town).map(|(item, _)| item)
            }
            _ => None,
        }
    }

    /// Does what the line on `row` says.
    fn choose(&mut self, row: usize, town: &mut Town<'_>) -> StoreEvent {
        let Some(choice) = self.page(town.view()).choice(row) else {
            return StoreEvent::Nothing;
        };
        self.marked = row;
        match choice {
            Choice::Back => return self.back(town),
            Choice::Topic(said) => return StoreEvent::Say(said),
            Choice::EnterPit(difficulty) => return StoreEvent::EnterPit(difficulty),
            Choice::TakeBounty => town.hero.bounty = Some(Bounty::offer(town.hero)),
            Choice::DropBounty => town.hero.bounty = None,
            Choice::BuyBox => return self.buy_box(town),
            Choice::Rest => {
                if let Some(why) = rest::refused(town.hero) {
                    self.over = Some(Over::Message(why));
                } else if rest::rest(town.hero) {
                    return StoreEvent::Rested;
                }
            }
            Choice::ClaimBounty => {
                let Some(bounty) = town.hero.bounty.clone() else {
                    return StoreEvent::Nothing;
                };
                // Tried on a copy: the item goes to Cain only if the gold fits.
                let mut after = town.hero.inventory.clone();
                if let Some(index) = bounty.item_in_pack(town.hero) {
                    after.take_from_grid(index);
                } else if !bounty.is_done(town.hero) {
                    return StoreEvent::Nothing;
                }
                if after.add_gold(bounty.gold as i32) > 0 {
                    self.over = Some(Over::Message("MAKE ROOM FOR THE GOLD FIRST"));
                } else {
                    town.hero.inventory = after;
                    town.hero.bounty = None;
                    town.hero.bounties_done += 1;
                    return StoreEvent::Paid(bounty.gold);
                }
            }
            Choice::Gossip => {
                let said = self.keeper.person().random_gossip(town.rng);
                return said.map_or(StoreEvent::Nothing, StoreEvent::Say);
            }
            Choice::Open(screen) => {
                // With nothing for sale there is no list to show.
                let empty = matches!(screen, Screen::Buy(stock)
                    if town.shops.items(stock).is_empty());
                if !empty {
                    self.open(screen, town.view());
                }
            }
            Choice::LookAtWirt => {
                if town.hero.inventory.take_gold(WIRT_LOOK_COST) {
                    self.open(Screen::Buy(Stock::Wirt), town.view());
                } else {
                    self.cover(Over::Message(no_deal(ShopError::NoGold)), town.view());
                }
            }
            Choice::Offer(deal) => {
                // Try the deal on copies first, so a hero who can't pay isn't asked.
                let (mut shops, mut hero) = (town.shops.clone(), town.hero.clone());
                let over = match deal.make(&mut shops, &mut hero) {
                    Ok(_) => Over::Confirm(deal),
                    Err(e) => Over::Message(no_deal(e)),
                };
                self.cover(over, town.view());
            }
            Choice::Agree(deal) => self.agree(deal, town),
        }
        StoreEvent::Chosen
    }

    /// Makes `deal` and goes back to the list.
    fn agree(&mut self, deal: Deal, town: &mut Town<'_>) {
        let done = deal.make(town.shops, town.hero);
        self.over = None;
        self.marked = self.marked_below;
        // Once Wirt's item or the last premium item is sold there is no
        // list left.
        if let Screen::Buy(stock) = self.screen
            && town.shops.items(stock).is_empty()
        {
            self.open(Screen::Main, town.view());
        }
        self.fix(town.view());
        match done {
            Err(e) => self.cover(Over::Message(no_deal(e)), town.view()),
            Ok(Some(place)) => self.cover(Over::Identified(place), town.view()),
            Ok(None) => {}
        }
    }

    /// Opens `screen` with its first line marked.
    fn open(&mut self, screen: Screen, town: TownView<'_>) {
        self.screen = screen;
        self.turned = Fade::default();
        self.first = 0;
        // (Not "repair all": the first item.)
        let has_all = matches!(screen, Screen::Repair | Screen::Identify);
        self.marked = if has_all { FIRST_ITEM } else { 0 };
        self.fix(town);
    }

    /// Lays `over` over the screen.
    fn cover(&mut self, over: Over, town: TownView<'_>) {
        self.marked_below = self.marked;
        self.turned = Fade::default();
        self.over = Some(over);
        self.marked = 0;
        self.fix(town);
    }

    /// Goes back one step: from a question to its list, from a list to the
    /// first screen, and from there out of the menu.
    /// Sells the hero one of Wirt's lucky boxes, if they can pay, have
    /// room and he has one left.
    fn buy_box(&mut self, town: &mut Town<'_>) -> StoreEvent {
        let hero = &mut *town.hero;
        let price = lucky::price(hero);
        if hero.boxes_this_visit >= lucky::PER_VISIT {
            return StoreEvent::Nothing;
        }
        if hero.inventory.gold() < price {
            self.over = Some(Over::Message("THAT IS MORE GOLD THAN YOU HAVE"));
            return StoreEvent::Chosen;
        }
        // Made first, to see that it fits; an item that won't is not sold.
        let mut found = hero.found_uniques;
        let mut maker = hero.clone();
        let item = lucky::open(&mut maker, town.rng);
        found |= maker.found_uniques;
        let mut after = hero.inventory.clone();
        if !after.take_gold(price) || after.auto_place(item.clone()).is_err() {
            self.over = Some(Over::Message("MAKE ROOM FIRST"));
            return StoreEvent::Chosen;
        }
        hero.inventory = after;
        hero.found_uniques = found;
        hero.boxes_this_visit += 1;
        hero.record.boxes_opened += 1;
        let said = match item.quality {
            Quality::Normal => "JUNK. BETTER LUCK NEXT TIME.",
            Quality::Magic => "SOMETHING MAGIC IS INSIDE!",
            Quality::Unique => "A UNIQUE ITEM! WHAT LUCK!",
        };
        self.over = Some(Over::Message(said));
        StoreEvent::BoxOpened
    }

    fn back(&mut self, town: &Town<'_>) -> StoreEvent {
        if self.over.take().is_some() {
            self.turned = Fade::default();
            self.marked = self.marked_below;
            self.fix(town.view());
            return StoreEvent::Chosen;
        }
        if matches!(self.screen, Screen::Main | Screen::Buy(Stock::Wirt)) {
            return StoreEvent::Leave;
        }
        let left = Choice::Open(self.screen);
        self.open(Screen::Main, town.view());
        let lines = self.page(town.view()).lines;
        if let Some(line) = lines.iter().find(|l| l.choice == Some(left)) {
            self.marked = line.row;
        }
        StoreEvent::Chosen
    }

    /// Draws the menu on the view with its corner at `view`; `pressed` is
    /// the scroll bar's arrow held down and `ticks` the game's clock.
    pub fn draw(
        &self,
        batch: &mut SpriteBatch,
        (font, art): (&Font, &BoxArt),
        view: [f32; 2],
        town: TownView<'_>,
        pressed: Option<StoreKey>,
        ticks: u64,
    ) {
        let page = self.page(town);
        let box_began = batch.len();
        art.draw_box(batch, view, page.wide);
        let page_began = batch.len();
        for &row in &page.dividers {
            let y = ROWS_TOP + ROW * row as f32 + ROW / 2.0;
            art.draw_divider(batch, view, page.wide, y);
        }
        let (left, full) = if page.wide { WIDE_TEXT } else { NARROW_TEXT };
        for line in &page.lines {
            let beside_bar = page.list.is_some() && (BAR_ROWS.0..=BAR_ROWS.1).contains(&line.row);
            let width = full - if beside_bar { BAR_ROOM } else { 0.0 };
            let text_width = font.width(&line.text);
            let (start, end) = match line.align {
                Align::Center => {
                    let start = left + ((width - text_width) / 2.0).floor();
                    (start, start + text_width)
                }
                Align::Left(margin) => (left + margin, left + width - margin),
                Align::Right(margin) => {
                    let end = left + width - margin;
                    (end - text_width, end)
                }
            };
            let y = line.top() + 2.0;
            let at = |x: f32| [view[0] + x, view[1] + y];
            font.draw(batch, &line.text, at(start), line.color);
            if let Some(price) = line.price {
                font.draw_right(batch, &price.to_string(), at(end), line.color);
            }
            if line.choice.is_some() && line.row == self.marked {
                art.draw_marker(batch, at(start - 20.0), ticks);
                art.draw_marker(batch, at(end + 5.0), ticks);
            }
        }
        if let Some(count) = page.list {
            self.draw_bar(batch, art, view, count, pressed);
        }
        batch.fade_since(page_began, self.turned.shown());
        batch.fade_since(box_began, self.opened.shown());
    }

    /// Draws the scroll bar of a list with `count` items.
    fn draw_bar(
        &self,
        batch: &mut SpriteBatch,
        art: &BoxArt,
        view: [f32; 2],
        count: usize,
        pressed: Option<StoreKey>,
    ) {
        let (top, bottom) = BAR_ROWS;
        let y_of = |row: usize| ROWS_TOP + 1.0 + ROW * row as f32;
        let mut part = |picture: usize, y: f32| {
            let at = [view[0] + BAR_LEFT, view[1] + y];
            batch.sprite(art.bar[picture], at, Shade::PLAIN);
        };
        let arrow = |key, up, down| if pressed == Some(key) { down } else { up };
        part(arrow(StoreKey::Up, UP, UP_PRESSED), y_of(top));
        part(arrow(StoreKey::Down, DOWN, DOWN_PRESSED), y_of(bottom));
        for row in top + 1..bottom {
            part(TRACK, y_of(row));
        }
        // The knob is where the marked item is in the whole list.
        let item = self.first + self.marked.saturating_sub(FIRST_ITEM) / ITEM_ROWS;
        let way = ROW * (bottom - top - 2) as f32;
        let last = count.saturating_sub(1);
        let share = item.min(last) as f32 / last.max(1) as f32;
        part(KNOB, y_of(top + 1) + (way * share).floor());
    }
}

/// The pit's page: its rules and every difficulty.
fn pit_page(page: &mut Page) {
    page.wide = true;
    page.text(2, "CHOOSE YOUR TRIAL");
    page.dividers.push(5);
    // Tight lines, so all five difficulties fit above BACK.
    page.text(7, "EVERY 10TH WAVE A WAY OUT OPENS:");
    page.text(8, "LEAVE THERE AND KEEP IT ALL.");
    page.text(9, "FALL, AND YOU LOSE WHAT YOU FOUND");
    page.text(10, "AND KEEP A QUARTER OF THE EXPERIENCE.");
    for (i, difficulty) in Difficulty::ALL.into_iter().enumerate() {
        let name = difficulty.name().to_uppercase();
        page.option(12 + 2 * i, name, Choice::EnterPit(difficulty));
    }
    page.option(BACK_ROW, "BACK", Choice::Back);
}

/// Cain's bounty page: the one on offer, the one under way, or the
/// reward of the one done.
fn bounty_page(page: &mut Page, hero: &Character) {
    page.wide = true;
    page.text(2, format!("BOUNTY {}", hero.bounties_done + 1));
    page.text(4, format!("YOUR GOLD: {}", hero.inventory.gold()));
    page.dividers.push(5);
    match &hero.bounty {
        None => {
            let offer = Bounty::offer(hero);
            let ask = match offer.bring {
                Some(_) => "BRING ME ONE OF THESE:".to_string(),
                None => format!("SLAY {} OF THESE:", offer.count),
            };
            page.text(8, ask);
            page.text(10, offer.what());
            page.text(13, format!("REWARD: {} GOLD", offer.gold));
            page.option(17, "TAKE IT", Choice::TakeBounty);
        }
        Some(bounty) if bounty.is_done(hero) => {
            let (said, take) = match bounty.bring {
                Some(_) => ("YOU HAVE FOUND IT. GIVE IT TO ME.", "GIVE IT TO CAIN"),
                None => ("THE BOUNTY IS DONE. WELL FOUGHT.", "TAKE THE REWARD"),
            };
            page.text(8, said);
            page.text(10, bounty.what());
            page.text(13, format!("REWARD: {} GOLD", bounty.gold));
            page.option(17, take, Choice::ClaimBounty);
        }
        Some(bounty) if bounty.bring.is_some() => {
            page.text(8, "BRING ME ONE OF THESE:");
            page.text(10, bounty.what());
            page.text(12, "CARRY IT IN YOUR PACK");
            page.text(14, format!("REWARD: {} GOLD", bounty.gold));
            page.option(18, "GIVE IT UP", Choice::DropBounty);
        }
        Some(bounty) => {
            page.text(8, format!("SLAY {} OF THESE:", bounty.count));
            page.text(10, bounty.name().to_uppercase());
            page.text(
                12,
                format!("SLAIN: {} OF {}", bounty.slain(hero), bounty.count),
            );
            page.text(14, format!("REWARD: {} GOLD", bounty.gold));
            page.option(18, "GIVE IT UP", Choice::DropBounty);
        }
    }
    page.option(BACK_ROW, "BACK", Choice::Back);
}

/// Wirt's lucky box: the price, what may be inside, how many are left.
fn lucky_page(page: &mut Page, hero: &Character) {
    page.wide = true;
    page.text(2, "WIRT'S LUCKY BOX");
    page.dividers.push(5);
    page.text(7, "A SEALED BOX. NO LOOKING INSIDE.");
    page.text(9, format!("PRICE: {} GOLD", lucky::price(hero)));
    let [plain, magic, strong, unique] = lucky::ODDS;
    page.text(11, format!("JUNK {plain}%   MAGIC {magic}%"));
    page.text(12, format!("STRONG MAGIC {strong}%   UNIQUE {unique}%"));
    let left = lucky::PER_VISIT.saturating_sub(hero.boxes_this_visit);
    page.text(14, format!("BOXES LEFT UNTIL YOUR NEXT TRIP DOWN: {left}"));
    if left > 0 {
        page.option(17, "BUY A BOX", Choice::BuyBox);
    } else {
        page.text(17, "COME BACK LATER.");
    }
    page.option(BACK_ROW, "BACK", Choice::Back);
}

/// A night at Ogden's: what it gives, what it costs, and when.
fn rest_page(page: &mut Page, hero: &Character) {
    page.wide = true;
    page.text(2, "A ROOM FOR THE NIGHT");
    page.dividers.push(5);
    page.text(7, "SLEEP WELL AND FIGHT BETTER:");
    page.text(9, "A TENTH MORE EXPERIENCE FOR");
    page.text(10, "10 MINUTES IN THE DUNGEON.");
    page.text(12, format!("PRICE: {} GOLD", rest::price(hero)));
    match rest::minutes_to_wait(hero) {
        0 => page.option(16, "REST", Choice::Rest),
        wait => {
            page.text(15, "YOU ARE NOT TIRED YET.");
            page.text(16, format!("COME BACK IN {wait} MINUTES OF PLAY."));
        }
    }
    page.option(BACK_ROW, "BACK", Choice::Back);
}

/// A potion of healing, mana or rejuvenation.
fn is_potion(item: &Item) -> bool {
    matches!(
        item.data().misc,
        Some(
            Misc::Healing
                | Misc::FullHealing
                | Misc::Mana
                | Misc::FullMana
                | Misc::Rejuvenation
                | Misc::FullRejuvenation
        )
    )
}

/// Why a deal fell through.
fn no_deal(why: ShopError) -> &'static str {
    match why {
        ShopError::NoGold => "THAT IS MORE GOLD THAN YOU HAVE",
        ShopError::NoRoom => "YOU HAVE NO ROOM FOR THAT",
        ShopError::NotPossible => "THAT CANNOT BE DONE",
    }
}

/// Where the hero's items are that pass `ok`: worn (if `worn`), in the
/// inventory, on the belt.
fn places(hero: &Character, worn: bool, ok: impl Fn(&Item) -> bool) -> impl Iterator<Item = Place> {
    let inventory = &hero.inventory;
    let body = inventory.worn().map(|(slot, _)| Place::Body(slot));
    let grid = (0..inventory.grid().len()).map(Place::Grid);
    let belt = (0..BELT_SIZE).map(Place::Belt);
    body.filter(move |_| worn)
        .chain(grid)
        .chain(belt)
        .filter(move |&p| shop::item_at(hero, p).is_some_and(&ok))
}

#[cfg(test)]
mod tests {
    use super::*;
    use d1_core::character::Class;
    use d1_core::item_data::base;
    use d1_core::quest::QuestId;

    /// A town to shop in.
    struct Visit {
        shops: Shops,
        hero: Character,
        quests: Quests,
        rng: Rng,
        classic: bool,
    }

    impl Visit {
        /// With `gold` in the hero's purse.
        fn new(gold: i32) -> Visit {
            let mut rng = Rng::new(7);
            let mut hero = Character::starting(Class::Warrior);
            let had = hero.inventory.gold();
            hero.inventory.take_gold(had);
            hero.inventory.add_gold(gold);
            let mut shops = Shops::new();
            shops.restock(&hero, &mut rng);
            Visit {
                shops,
                hero,
                quests: Quests::every(),
                rng,
                classic: false,
            }
        }

        fn town(&mut self) -> Town<'_> {
            Town {
                shops: &mut self.shops,
                hero: &mut self.hero,
                quests: &self.quests,
                rng: &mut self.rng,
                classic: self.classic,
            }
        }
    }

    /// The middle of `row` at `x` of the view.
    fn at(x: f32, row: usize) -> (f32, f32) {
        (x, ROWS_TOP + ROW * row as f32 + 5.0)
    }

    const VIEW: [f32; 2] = [0.0, 0.0];

    #[test]
    fn everyone_but_the_wounded_man_and_the_cows_has_a_menu() {
        assert_eq!(Keeper::of(Townsperson::Griswold), Some(Keeper::Smith));
        assert_eq!(Keeper::of(Townsperson::Cow), None);
        assert_eq!(Keeper::of(Townsperson::WoundedMan), None);
        assert_eq!(Keeper::Drunk.person(), Townsperson::Farnham);
    }

    #[test]
    fn everything_is_repaired_or_identified_at_once() {
        for (screen, keeper) in [
            (Screen::Repair, Keeper::Smith),
            (Screen::Identify, Keeper::Elder),
        ] {
            let mut visit = Visit::new(0);
            for _ in 0..6 {
                let mut item = Item::known(base("dagger"), &mut Rng::new(3));
                item.durability = 1;
                item.quality = Quality::Magic;
                item.identified = screen == Screen::Repair;
                visit.hero.inventory.auto_place(item).unwrap();
            }
            let mut town = visit.town();
            let mut store = Store::new(keeper, town.view());
            store.open(screen, town.view());
            assert_eq!(store.marked, FIRST_ITEM);
            let (deal, count, cost) = store.all_deal(town.view()).unwrap();
            assert_eq!(count, 6);
            // One gold short: nothing is done, and nobody asks.
            town.hero.inventory.add_gold(cost - 1);
            store.click(at(320.0, ALL_ROW), VIEW, &mut town);
            assert!(matches!(store.over, Some(Over::Message(_))));
            assert_eq!(store.deals(town.view()).len(), 6);
            store.key(StoreKey::Escape, &mut town);
            town.hero.inventory.add_gold(1);
            store.click(at(320.0, ALL_ROW), VIEW, &mut town);
            assert_eq!(store.over, Some(Over::Confirm(deal)));
            store.click(at(320.0, 18), VIEW, &mut town);
            assert_eq!(town.hero.inventory.gold(), 0);
            assert!(store.deals(town.view()).is_empty() && store.over.is_none());
        }
    }

    #[test]
    fn a_scrolled_list_goes_up_before_repair_all() {
        let mut visit = Visit::new(1000);
        for _ in 0..6 {
            let mut item = Item::known(base("dagger"), &mut Rng::new(3));
            item.durability = 1;
            visit.hero.inventory.auto_place(item).unwrap();
        }
        let mut town = visit.town();
        let mut store = Store::new(Keeper::Smith, town.view());
        store.open(Screen::Repair, town.view());
        store.first = 1;
        store.key(StoreKey::Up, &mut town);
        assert_eq!((store.first, store.marked), (0, FIRST_ITEM));
        store.key(StoreKey::Up, &mut town);
        assert_eq!((store.first, store.marked), (0, ALL_ROW));
    }

    #[test]
    fn pepin_sells_adrias_goods_too() {
        let mut visit = Visit::new(1000);
        let goods = visit.shops.items(Stock::Witch).len();
        let mut town = visit.town();
        let mut store = Store::new(Keeper::Healer, town.view());
        for key in [StoreKey::Down, StoreKey::Down, StoreKey::Enter] {
            store.key(key, &mut town);
        }
        assert_eq!(store.screen, Screen::Buy(Stock::Witch));
        assert_eq!(store.deals(town.view()).len(), goods);
        store.key(StoreKey::Escape, &mut town);
        assert_eq!((store.screen, store.marked), (Screen::Main, 16));
    }

    #[test]
    fn buying_asks_first_and_returns_to_the_list() {
        let mut visit = Visit::new(1000);
        let mut town = visit.town();
        let mut store = Store::new(Keeper::Healer, town.view());
        assert_eq!(store.marked, 12, "talking is marked first");
        assert_eq!(store.key(StoreKey::Down, &mut town), StoreEvent::Moved);
        assert_eq!(store.key(StoreKey::Enter, &mut town), StoreEvent::Chosen);
        assert_eq!(store.screen, Screen::Buy(Stock::Healer));
        // The first item, by a click on the line below its name.
        store.click(at(200.0, 6), VIEW, &mut town);
        let deal = Deal::Buy(Stock::Healer, 0);
        assert_eq!(store.over, Some(Over::Confirm(deal)));
        let price = deal.item(town.view()).unwrap().1;
        store.click(at(320.0, 18), VIEW, &mut town);
        assert_eq!((store.over, store.marked), (None, 5));
        assert_eq!(town.hero.inventory.gold(), 1000 - price);
        // Esc leads to the first screen, then out.
        assert_eq!(store.key(StoreKey::Escape, &mut town), StoreEvent::Chosen);
        assert_eq!((store.screen, store.marked), (Screen::Main, 14));
        assert_eq!(store.key(StoreKey::Escape, &mut town), StoreEvent::Leave);
    }

    #[test]
    fn a_quick_click_sells_without_asking_but_never_buys() {
        let mut visit = Visit::new(1000);
        let sword = d1_core::item_data::base("short_sword");
        let sword = Item::known(sword, &mut Rng::new(1));
        visit.hero.inventory.auto_place(sword).unwrap();
        let mut town = visit.town();
        let mut store = Store::new(Keeper::Smith, town.view());
        store.open(Screen::Sell(Buyer::Smith), town.view());
        let goods = store.deals(town.view()).len();
        store.quick_click(at(200.0, 5), VIEW, &mut town);
        assert_eq!(store.over, None);
        assert_eq!(store.deals(town.view()).len(), goods - 1);
        assert!(town.hero.inventory.gold() > 1000);
        store.open(Screen::Buy(Stock::Smith), town.view());
        store.quick_click(at(200.0, 5), VIEW, &mut town);
        assert!(matches!(store.over, Some(Over::Confirm(Deal::Buy(..)))));
    }

    #[test]
    fn every_pit_difficulty_fits_above_back() {
        let mut page = Page::default();
        pit_page(&mut page);
        let rows: Vec<usize> = page.lines.iter().map(|l| l.row).collect();
        let last = *rows.iter().filter(|&&r| r != BACK_ROW).max().unwrap();
        assert!(last + 2 <= BACK_ROW, "a line at row {last} crowds BACK");
        let mut sorted = rows.clone();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(sorted.len(), rows.len(), "two lines on one row");
    }

    #[test]
    fn the_pit_opens_at_level_ten() {
        let mut visit = Visit::new(0);
        let entry = |visit: &mut Visit| {
            let store = Store::new(Keeper::Grave, visit.town().view());
            let page = store.page(visit.town().view());
            page.lines
                .iter()
                .any(|l| l.choice == Some(Choice::Open(Screen::Pit)))
        };
        assert!(!entry(&mut visit), "a new hero is turned away");
        visit.hero.level = PIT_LEVEL;
        assert!(entry(&mut visit));
    }

    #[test]
    fn cain_gives_bounties_and_pays_for_them() {
        let mut visit = Visit::new(0);
        let mut store = Store::new(Keeper::Elder, visit.town().view());
        let row_of = |store: &Store, visit: &mut Visit, wanted: Choice| {
            let page = store.page(visit.town().view());
            page.lines
                .iter()
                .find(|l| l.choice == Some(wanted))
                .map(|l| l.row)
        };
        let bounties = row_of(&store, &mut visit, Choice::Open(Screen::Bounty)).unwrap();
        store.choose(bounties, &mut visit.town());
        let take = row_of(&store, &mut visit, Choice::TakeBounty).unwrap();
        store.choose(take, &mut visit.town());
        let bounty = visit.hero.bounty.clone().expect("taken");
        assert_eq!(
            row_of(&store, &mut visit, Choice::ClaimBounty),
            None,
            "not done yet"
        );
        for _ in 0..bounty.count {
            visit.hero.kills.add(&bounty.kind);
        }
        let claim = row_of(&store, &mut visit, Choice::ClaimBounty).unwrap();
        let paid = store.choose(claim, &mut visit.town());
        assert_eq!(paid, StoreEvent::Paid(bounty.gold));
        assert_eq!(visit.hero.inventory.gold(), bounty.gold as i32);
        assert_eq!(
            (visit.hero.bounty.is_none(), visit.hero.bounties_done),
            (true, 1)
        );
        // An item bounty: the item goes to Cain with the reward paid.
        let wanted = d1_core::bounty::Wanted {
            kind: d1_core::item_data::ItemKind::Ring,
            quality: d1_core::item::Quality::Magic,
        };
        visit.hero.bounty = Some(Bounty {
            kind: String::new(),
            count: 1,
            from: 0,
            gold: 700,
            bring: Some(wanted),
        });
        assert_eq!(row_of(&store, &mut visit, Choice::ClaimBounty), None);
        let mut ring = Item::plain(d1_core::item_data::base("ring"), 0, &mut Rng::new(1));
        ring.quality = d1_core::item::Quality::Magic;
        visit.hero.inventory.auto_place(ring).unwrap();
        let items = visit.hero.inventory.grid().len();
        let claim = row_of(&store, &mut visit, Choice::ClaimBounty).unwrap();
        store.choose(claim, &mut visit.town());
        assert_eq!(visit.hero.inventory.gold(), bounty.gold as i32 + 700);
        assert!(
            visit.hero.inventory.grid().len() < items,
            "the ring is gone"
        );
        assert_eq!(visit.hero.bounties_done, 2);
    }

    /// The row of the line that makes `wanted`.
    fn row(store: &Store, visit: &mut Visit, wanted: Choice) -> Option<usize> {
        let page = store.page(visit.town().view());
        page.lines
            .iter()
            .find(|l| l.choice == Some(wanted))
            .map(|l| l.row)
    }

    #[test]
    fn a_classic_town_has_only_the_menus_of_the_original() {
        let ours = [
            (Keeper::Elder, Screen::Bounty),
            (Keeper::Boy, Screen::Lucky),
            (Keeper::Tavern, Screen::Rest),
            (Keeper::Healer, Screen::Buy(Stock::Witch)),
        ];
        let offers = |store: &Store, visit: &mut Visit, wanted: Choice| {
            let page = store.page(visit.town().view());
            page.lines.iter().any(|l| l.choice == Some(wanted))
        };
        for classic in [false, true] {
            let mut visit = Visit::new(1000);
            visit.classic = classic;
            for (keeper, screen) in ours {
                let store = Store::new(keeper, visit.town().view());
                let there = offers(&store, &mut visit, Choice::Open(screen));
                assert_eq!(there, !classic, "{keeper:?}");
            }
            let witch = Store::new(Keeper::Witch, visit.town().view());
            let buy = Choice::Open(Screen::Buy(Stock::Witch));
            assert!(offers(&witch, &mut visit, buy));
        }
    }

    #[test]
    fn wirt_sells_three_lucky_boxes_a_visit() {
        let mut visit = Visit::new(20_000);
        let mut store = Store::new(Keeper::Boy, visit.town().view());
        let open = row(&store, &mut visit, Choice::Open(Screen::Lucky)).unwrap();
        store.choose(open, &mut visit.town());
        for bought in 1..=3 {
            store.over = None;
            let buy = row(&store, &mut visit, Choice::BuyBox).unwrap();
            let items = visit.hero.inventory.grid().len();
            assert_eq!(store.choose(buy, &mut visit.town()), StoreEvent::BoxOpened);
            assert_eq!(visit.hero.boxes_this_visit, bought);
            assert!(
                visit.hero.inventory.grid().len() > items,
                "the item is in the pack"
            );
        }
        store.over = None;
        assert_eq!(row(&store, &mut visit, Choice::BuyBox), None, "sold out");
        assert_eq!(visit.hero.inventory.gold(), 20_000 - 3 * 1000);
        assert_eq!(visit.hero.record.boxes_opened, 3);
    }

    #[test]
    fn ogden_lets_a_room_for_the_night() {
        let mut visit = Visit::new(5000);
        let mut store = Store::new(Keeper::Tavern, visit.town().view());
        let open = row(&store, &mut visit, Choice::Open(Screen::Rest)).unwrap();
        store.choose(open, &mut visit.town());
        let sleep = row(&store, &mut visit, Choice::Rest).unwrap();
        assert_eq!(store.choose(sleep, &mut visit.town()), StoreEvent::Rested);
        assert_eq!(visit.hero.inventory.gold(), 5000 - 100);
        assert!(visit.hero.rested_ticks > 0);
        assert_eq!(row(&store, &mut visit, Choice::Rest), None, "not tired yet");
    }

    #[test]
    fn the_no_potions_rule_empties_pepins_potions() {
        let mut visit = Visit::new(5000);
        let store = Store {
            screen: Screen::Buy(Stock::Healer),
            ..Store::new(Keeper::Healer, visit.town().view())
        };
        let all = store.deals(visit.town().view()).len();
        visit.quests.rules.no_potions = true;
        let left = store.deals(visit.town().view());
        assert!(left.len() < all, "{} of {all}", left.len());
        for deal in left {
            let Deal::Buy(stock, i) = deal else {
                unreachable!()
            };
            assert!(!is_potion(visit.shops.items(stock)[i]));
        }
    }

    #[test]
    fn the_mouse_marks_the_line_it_moves_to() {
        let mut visit = Visit::new(5000);
        let mut store = Store::new(Keeper::Smith, visit.town().view());
        let stops = store.page(visit.town().view()).stops();
        let (first, last) = (stops[0], *stops.last().unwrap());
        assert_eq!(store.marked, first);
        let (x, y) = at(480.0, last);
        store.point((x, y), VIEW, visit.town().view());
        assert_eq!(store.marked, first, "it only lies there");
        store.point((x + 1.0, y), VIEW, visit.town().view());
        assert_eq!(store.marked, last);
        store.key(StoreKey::Up, &mut visit.town());
        let now = store.marked;
        store.point((x + 1.0, y), VIEW, visit.town().view());
        assert_eq!(store.marked, now, "the key counts");
    }

    #[test]
    fn without_gold_there_is_a_message() {
        let mut visit = Visit::new(0);
        let mut town = visit.town();
        let mut store = Store::new(Keeper::Smith, town.view());
        store.open(Screen::Buy(Stock::Smith), town.view());
        store.key(StoreKey::Enter, &mut town);
        let message = Over::Message(no_deal(ShopError::NoGold));
        assert_eq!(store.over, Some(message));
        store.key(StoreKey::Enter, &mut town);
        assert_eq!((store.over, store.marked), (None, 5));
    }

    #[test]
    fn lists_scroll_at_their_ends() {
        let mut visit = Visit::new(0);
        let mut town = visit.town();
        let mut store = Store::new(Keeper::Smith, town.view());
        store.open(Screen::Buy(Stock::Smith), town.view());
        let last = town.shops.items(Stock::Smith).len() - ITEMS_SHOWN;
        assert!(last > 0);
        for _ in 0..last + 10 {
            store.key(StoreKey::Down, &mut town);
        }
        assert_eq!((store.marked, store.first), (17, last));
        // The arrow of the scroll bar goes up again.
        let up = store.click(at(605.0, 4), VIEW, &mut town);
        assert_eq!((up, store.marked), (StoreEvent::Moved, 13));
        store.key(StoreKey::PageUp, &mut town);
        assert_eq!((store.marked, store.first), (5, last));
        store.key(StoreKey::PageUp, &mut town);
        assert_eq!(store.first, last.saturating_sub(ITEMS_SHOWN));
    }

    #[test]
    fn an_empty_list_only_leads_back() {
        let mut visit = Visit::new(0);
        let mut town = visit.town();
        let mut store = Store::new(Keeper::Witch, town.view());
        store.open(Screen::Recharge, town.view());
        assert_eq!(store.marked, BACK_ROW);
        assert!(store.page(town.view()).list.is_none());
        store.key(StoreKey::Enter, &mut town);
        assert_eq!((store.screen, store.marked), (Screen::Main, 18));
    }

    #[test]
    fn many_topics_fit_above_the_way_back() {
        let mut visit = Visit::new(0);
        QuestId::ALL.into_iter().for_each(|q| visit.quests.start(q));
        let town = visit.town();
        for keeper in [Keeper::Smith, Keeper::Tavern, Keeper::Elder] {
            let mut store = Store::new(keeper, town.view());
            store.open(Screen::Talk, town.view());
            let rows = store.page(town.view()).stops();
            assert!(rows.windows(2).all(|w| w[0] < w[1]), "{rows:?}");
            assert!(rows[0] > 5, "{rows:?}");
        }
    }

    #[test]
    fn cain_tells_what_an_item_is() {
        let mut visit = Visit::new(1000);
        for index in [3, 40] {
            let mut item = Item::unique_item(index, &mut visit.rng);
            item.identified = index == 3;
            visit.hero.inventory.auto_place(item).unwrap();
        }
        let mut town = visit.town();
        let mut store = Store::new(Keeper::Elder, town.view());
        store.click(at(480.0, 14), VIEW, &mut town);
        store.click(at(200.0, 5), VIEW, &mut town);
        store.click(at(320.0, 18), VIEW, &mut town);
        assert!(matches!(store.over, Some(Over::Identified(_))));
        assert_eq!(town.hero.inventory.gold(), 1000 - IDENTIFY_COST);
        store.click(at(320.0, 18), VIEW, &mut town);
        assert_eq!((store.over, store.marked), (None, BACK_ROW));
    }
}
