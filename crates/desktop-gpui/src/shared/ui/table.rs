//! `table.tsx`: a cyan header, striped rows and column rules.
//!
//! GPUI has no table layout, so every row takes the same [`Column`] list. Long
//! lists can put [`TableHeader`] and [`TableRow`] in a `uniform_list` inside
//! [`table_frame`]; [`Table`] is the convenience for short ones.

use std::rc::Rc;

use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, ClickEvent, Div, ElementId, FontWeight, Pixels, SharedString, StyleRefinement,
    Window, div, px,
};

use crate::shared::theme::{PaletteExt as _, RADIUS_LG};

type ClickHandler = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// The corner radius just inside the frame's 1px border. GPUI clips children to
/// a rectangle, so filled rows at either end round their own corners.
pub const INNER_RADIUS: Pixels = px(9.);

/// One column: its title and how it takes up width.
#[derive(Clone, Debug)]
pub struct Column {
    title: SharedString,
    width: Option<Pixels>,
    grow: f32,
    end: bool,
    top: bool,
    checkbox: bool,
}

impl Column {
    /// A column that shares the free width equally.
    pub fn new(title: impl Into<SharedString>) -> Self {
        Self {
            title: title.into(),
            width: None,
            grow: 1.,
            end: false,
            top: false,
            checkbox: false,
        }
    }

    /// A fixed width, padding included.
    pub fn width(mut self, width: Pixels) -> Self {
        self.width = Some(width);
        self
    }

    /// The share of the free width; the default is 1.
    pub fn grow(mut self, grow: f32) -> Self {
        self.grow = grow;
        self
    }

    /// Aligns to the right.
    pub fn end(mut self) -> Self {
        self.end = true;
        self
    }

    /// Aligns body cells to the top of the row (`align-top`).
    pub fn top(mut self) -> Self {
        self.top = true;
        self
    }

    /// Drops the end padding, as a cell holding a checkbox does.
    pub fn checkbox(mut self) -> Self {
        self.checkbox = true;
        self
    }

    fn cell(&self, last: bool) -> Div {
        let mut cell = div()
            .flex()
            .items_center()
            .min_w_0()
            .overflow_hidden()
            .whitespace_nowrap()
            .pl_4()
            .when(!self.checkbox, |this| this.pr_4())
            .when(self.end, |this| this.justify_end())
            .when(!last, |this| this.border_r_1());
        match self.width {
            Some(width) => cell.w(width).flex_shrink_0(),
            None => {
                let style = cell.style();
                style.flex_grow = Some(self.grow);
                style.flex_shrink = Some(1.);
                style.flex_basis = Some(px(0.).into());
                cell
            }
        }
    }
}

/// The bordered surface around a table.
pub fn table_frame(cx: &App) -> Div {
    let p = cx.palette();
    div()
        .relative()
        .w_full()
        .overflow_hidden()
        .rounded(RADIUS_LG)
        .border_1()
        .border_color(p.border)
        .bg(p.card)
}

/// ```ignore
/// TableHeader::new(&columns)
/// ```
#[derive(IntoElement)]
pub struct TableHeader {
    columns: Rc<[Column]>,
    bare: bool,
    first: Option<AnyElement>,
}

impl TableHeader {
    pub fn new(columns: &Rc<[Column]>) -> Self {
        Self {
            columns: columns.clone(),
            bare: false,
            first: None,
        }
    }

    /// Replaces the first title, for example with a select-all checkbox.
    pub fn first(mut self, content: impl IntoElement) -> Self {
        self.first = Some(content.into_any_element());
        self
    }

    /// Keeps the corners square, for a table without [`table_frame`].
    pub fn bare(mut self) -> Self {
        self.bare = true;
        self
    }
}

impl RenderOnce for TableHeader {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = *cx.palette();
        let divider = p.ink.opacity(0.15);
        let count = self.columns.len();
        let mut first = self.first;
        div()
            .flex()
            .w_full()
            .border_b_1()
            .border_color(divider)
            .bg(p.secondary)
            .when(!self.bare, |this| this.rounded_t(INNER_RADIUS))
            .text_sm()
            .line_height(px(20.))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(p.secondary_foreground)
            .children(self.columns.iter().enumerate().map(|(index, column)| {
                column
                    .cell(index + 1 == count)
                    .py_3()
                    .border_color(divider)
                    .child(match first.take().filter(|_| index == 0) {
                        Some(content) => content,
                        None => column.title.clone().into_any_element(),
                    })
            }))
    }
}

/// ```ignore
/// TableRow::new(("model", index), &columns).index(index).cell(name).cell(size)
/// ```
#[derive(IntoElement)]
pub struct TableRow {
    id: ElementId,
    columns: Rc<[Column]>,
    index: usize,
    selected: bool,
    last: bool,
    bare: bool,
    cells: Vec<AnyElement>,
    on_click: Option<ClickHandler>,
}

impl TableRow {
    pub fn new(id: impl Into<ElementId>, columns: &Rc<[Column]>) -> Self {
        Self {
            id: id.into(),
            columns: columns.clone(),
            index: 0,
            selected: false,
            last: false,
            bare: false,
            cells: Vec::new(),
            on_click: None,
        }
    }

    /// The position in the list, which decides the stripe.
    pub fn index(mut self, index: usize) -> Self {
        self.index = index;
        self
    }

    pub fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }

    /// Drops the bottom rule of the final row and rounds its corners.
    pub fn last(mut self, last: bool) -> Self {
        self.last = last;
        self
    }

    /// Keeps the corners square, for a table without [`table_frame`].
    pub fn bare(mut self) -> Self {
        self.bare = true;
        self
    }

    /// The content of the next column.
    pub fn cell(mut self, content: impl IntoElement) -> Self {
        self.cells.push(content.into_any_element());
        self
    }

    pub fn on_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_click = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for TableRow {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = *cx.palette();
        let count = self.columns.len();
        div()
            .id(self.id)
            .flex()
            .w_full()
            .text_sm()
            .line_height(px(20.))
            .when(!self.last, |this| this.border_b_1().border_color(p.border))
            .when(self.last && !self.bare, |this| this.rounded_b(INNER_RADIUS))
            // Rows count from 1 in CSS, so the second row is the first even one.
            .when(self.index % 2 == 1, |this| this.bg(p.muted.opacity(0.5)))
            .when(self.selected, |this| this.bg(p.muted))
            .hover(move |style| style.bg(p.muted))
            .when_some(self.on_click, |this, on_click| {
                this.on_click(move |event, window, cx| on_click(event, window, cx))
            })
            .children(self.columns.iter().zip(self.cells).enumerate().map(
                |(index, (column, cell))| {
                    column
                        .cell(index + 1 == count)
                        .py(px(10.))
                        .when(column.top, |this| this.items_start())
                        .border_color(p.border)
                        .child(cell)
                },
            ))
    }
}

/// A short table: header, rows, then an optional footer row and caption.
///
/// ```ignore
/// let columns: Rc<[Column]> = [Column::new(name), Column::new(size).width(px(120.)).end()].into();
/// Table::new("models", &columns).row(TableRow::new("a", &columns).cell("a").cell("1 GiB"))
/// ```
#[derive(IntoElement)]
pub struct Table {
    id: ElementId,
    columns: Rc<[Column]>,
    rows: Vec<TableRow>,
    footer: Option<TableRow>,
    caption: Option<SharedString>,
    bare: bool,
    min_width: Option<Pixels>,
    style: StyleRefinement,
}

impl Table {
    pub fn new(id: impl Into<ElementId>, columns: &Rc<[Column]>) -> Self {
        Self {
            id: id.into(),
            columns: columns.clone(),
            rows: Vec::new(),
            footer: None,
            caption: None,
            bare: false,
            min_width: None,
            style: StyleRefinement::default(),
        }
    }

    pub fn row(mut self, row: TableRow) -> Self {
        self.rows.push(row);
        self
    }

    pub fn rows(mut self, rows: impl IntoIterator<Item = TableRow>) -> Self {
        self.rows.extend(rows);
        self
    }

    /// A summary row on a muted band.
    pub fn footer(mut self, footer: TableRow) -> Self {
        self.footer = Some(footer);
        self
    }

    pub fn caption(mut self, caption: impl Into<SharedString>) -> Self {
        self.caption = Some(caption.into());
        self
    }

    /// Skips the frame when the caller already provides one.
    pub fn bare(mut self) -> Self {
        self.bare = true;
        self
    }

    /// Below this width the table scrolls sideways.
    pub fn min_width(mut self, width: Pixels) -> Self {
        self.min_width = Some(width);
        self
    }
}

impl Styled for Table {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl RenderOnce for Table {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = *cx.palette();
        let count = self.rows.len();
        let has_footer = self.footer.is_some();
        let bare = self.bare;
        let header = TableHeader::new(&self.columns);
        let body = div()
            .flex()
            .flex_col()
            .w_full()
            .when_some(self.min_width, |this, width| this.min_w(width))
            .child(if bare { header.bare() } else { header })
            .children(self.rows.into_iter().enumerate().map(|(index, row)| {
                // Above a footer the final row is not at the frame's corners.
                let last = index + 1 == count;
                let row = row.index(index).last(last);
                if bare || (last && has_footer) {
                    row.bare()
                } else {
                    row
                }
            }))
            .when_some(self.footer, |this, footer| {
                this.child(
                    div()
                        .border_t_1()
                        .border_color(p.border)
                        .bg(p.muted.opacity(0.5))
                        .when(!bare, |this| this.rounded_b(INNER_RADIUS))
                        .font_weight(FontWeight::MEDIUM)
                        .child(if bare {
                            footer.last(true).bare()
                        } else {
                            footer.last(true)
                        }),
                )
            });
        let scroll = div().id(self.id).w_full().overflow_x_scroll().child(body);
        let frame = if self.bare {
            div().w_full().child(scroll)
        } else {
            table_frame(cx).child(scroll)
        };
        let mut table = div().flex().flex_col().w_full().child(frame).when_some(
            self.caption,
            |this, caption| {
                this.child(
                    div()
                        .mt_4()
                        .text_sm()
                        .text_color(p.muted_foreground)
                        .child(caption),
                )
            },
        );
        table.style().refine(&self.style);
        table
    }
}
