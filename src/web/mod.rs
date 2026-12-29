use percent_encoding::{NON_ALPHANUMERIC, utf8_percent_encode};
use serde::Deserialize;
use topcoat::Result;
use topcoat::context::Cx;
use topcoat::metadata::Metadata;
use topcoat::router::content::Form;
use topcoat::router::error::see_other;
use topcoat::router::parse_query_params;
use topcoat::router::response::{IntoResponse, Response};
use topcoat::router::{Body, Slot, StatusCode, header, layout, page, path_param, route};
use topcoat::view::{BoxView, Unescaped, View, ViewExt, view};

use crate::clock::{format_rfc3339, now_unix, parse_publish_at};
use crate::error::AppError;
use crate::listing::{ListOptions, ListParams, fetch_list};
use crate::state::{self, AppState};
use crate::store;
use crate::user::{User, can_read};

path_param!(id);

const BASE_CSS: &str = r#"
    :root {
      color-scheme: dark;
      /* Everforest dark, medium */
      --bg: #2d353b;
      --bg-alt: #343f44;
      --bg-elev: #3d484d;
      --bg-soft: #475258;
      --border: #475258;
      --fg: #d3c6aa;
      --muted: #9da9a0;
      --accent: #a7c080;
      --accent-hover: #b8d194;
      --accent-fg: #2d353b;
      --red: #e67e80;
      --yellow: #dbbc7f;
      --blue: #7fbbb3;
      --purple: #d699b6;
      --aqua: #83c092;
    }
    * { box-sizing: border-box; }
    body { font-family: ui-monospace, SFMono-Regular, Menlo, monospace;
           max-width: 96rem; margin: 2rem auto; padding: 0 1rem; line-height: 1.5;
           background: var(--bg); color: var(--fg); }
    a { color: var(--blue); }

    header { display: flex; justify-content: space-between; align-items: flex-start;
             gap: 1rem; margin-bottom: 1.5rem; padding-bottom: 1rem;
             border-bottom: 1px solid var(--border); }
    h1 { margin: 0; font-size: 1.5rem; color: var(--accent); }
    h1 a { text-decoration: none; color: inherit; }
    .tagline { margin: 0.15rem 0 0; color: var(--muted); font-size: 0.9rem; }
    .button { display: inline-flex; align-items: center; padding: 0.35rem 0.8rem;
              border-radius: 6px; background: var(--accent); color: var(--accent-fg);
              text-decoration: none; white-space: nowrap; font-weight: bold; }
    .button:hover { background: var(--accent-hover); }

    /* Search */
    .search { display: flex; gap: 0.5rem; align-items: center; margin: 1.5rem 0 0; }
    .search input[type="search"] { flex: 1; min-width: 0; padding: 0.35rem 0.6rem; font: inherit;
        background: var(--bg-alt); color: var(--fg); border: 1px solid var(--border);
        border-radius: 6px; }
    .search input[type="search"]::placeholder { color: var(--muted); }
    .search input[type="search"]:focus { outline: none; border-color: var(--accent); }
    .search button { font: inherit; padding: 0.35rem 0.8rem; cursor: pointer;
        background: var(--accent); color: var(--accent-fg); border: 1px solid var(--accent);
        border-radius: 6px; font-weight: bold; }
    .search button:hover { background: var(--accent-hover); border-color: var(--accent-hover); }
    .search .clear { color: var(--muted); text-decoration: none; font-size: 0.85rem; }
    .search .clear:hover { color: var(--fg); text-decoration: underline; }

    /* Visibility toggles */
    .filters { display: flex; gap: 0.6rem; align-items: center; flex-wrap: wrap;
               margin: 1rem 0 1.5rem; }
    .toggle { display: inline-flex; align-items: center; padding: 0.3rem 0.8rem;
              border: 1px solid var(--border); border-radius: 999px; text-decoration: none;
              color: var(--muted); user-select: none;
              transition: background-color 0.15s, border-color 0.15s, color 0.15s; }
    .toggle:hover { border-color: var(--muted); color: var(--fg); }
    .toggle.on { background: var(--accent); border-color: var(--accent); color: var(--accent-fg);
                 font-weight: bold; }
    .hint { color: var(--muted); font-size: 0.8rem; }
    .filters .spacer { flex: 1; }

    /* Listing table */
    .table-wrap { overflow-x: auto; }
    table { width: 100%; min-width: 72rem; border-collapse: collapse; table-layout: fixed; }
    th, td { text-align: left; padding: 0.4rem 0.5rem; border-bottom: 1px solid var(--border);
             white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
    th { font-size: 0.8rem; text-transform: uppercase; color: var(--muted); }
    tbody tr:hover { background: var(--bg-alt); }
    th:nth-child(1) { width: 6rem; }
    th:nth-child(3) { width: 6rem; }
    th:nth-child(4), th:nth-child(5) { width: 14rem; }
    th:nth-child(6) { width: 15rem; }
    th:nth-child(7) { width: 3rem; }
    th a { color: inherit; text-decoration: none; white-space: nowrap; }
    th a:hover { color: var(--fg); text-decoration: underline; }
    th a.active { color: var(--accent); }
    .arrow { opacity: 0.75; }
    td.id { font-weight: bold; }
    td.title { color: var(--fg); }
    .scheduled { color: var(--yellow); }
    .empty { text-align: center; color: var(--muted); padding: 2rem; }

    /* Pagination */
    nav { display: flex; gap: 1rem; align-items: center; margin-top: 1.5rem; }
    nav .spacer { flex: 1; }
    nav a { color: var(--muted); text-decoration: none; }
    nav a:hover { color: var(--fg); text-decoration: underline; }

    /* Forms */
    form.new { display: flex; flex-direction: column; gap: 1rem; max-width: 48rem; }
    form.new label { display: flex; flex-direction: column; gap: 0.3rem;
                     font-size: 0.85rem; color: var(--muted); }
    form.new label.checkbox { flex-direction: row; align-items: center; gap: 0.5rem; }
    form.new input, form.new textarea { font: inherit; padding: 0.5rem 0.6rem;
        background: var(--bg-alt); color: var(--fg); border: 1px solid var(--border);
        border-radius: 6px; }
    form.new input:focus, form.new textarea:focus { outline: none; border-color: var(--accent); }
    form.new textarea { resize: vertical; min-height: 12rem; }
    form.new button { align-self: flex-start; font: inherit; padding: 0.4rem 1rem;
        cursor: pointer; background: var(--accent); color: var(--accent-fg);
        border: 1px solid var(--accent); border-radius: 6px; font-weight: bold; }
    form.new button:hover { background: var(--accent-hover); border-color: var(--accent-hover); }
    .error-banner { margin: 0 0 1rem; padding: 0.5rem 0.75rem; border-radius: 6px;
                    border: 1px solid var(--red); color: var(--red); background: var(--bg-alt); }
    .card { border: 1px solid var(--border); border-radius: 8px; padding: 1.25rem;
            background: var(--bg-alt); }
    .card .id { font-size: 1.4rem; font-weight: bold; color: var(--accent); }
    .card .meta { color: var(--muted); font-size: 0.9rem; margin-top: 0.25rem; }

    /* Error page */
    .error { text-align: center; padding: 3rem 0; }
    .error .code { font-size: 3rem; font-weight: bold; margin: 0; color: var(--red); }
    .error .message { color: var(--muted); }
"#;

#[layout("/", with(Metadata::new().title("cocoon")))]
pub(crate) async fn root_layout(cx: &Cx, slot: Slot<'_>) -> Result<impl View> {
    Ok(view! {
        <!DOCTYPE html>
        <html lang="en">
            <head>
                topcoat::metadata::tags()
                <style>(Unescaped::new_unchecked(BASE_CSS))</style>
            </head>
            <body>
                <header>
                    <div>
                        <h1><a href="/">"cocoon"</a></h1>
                        <p class="tagline">"a time-locked pastebin"</p>
                    </div>
                    <a class="button" href="/new">"new paste"</a>
                </header>
                <main>(slot)</main>
            </body>
        </html>
    })
}

fn error_page<'a>(cx: &'a Cx, error: &AppError) -> BoxView<'a> {
    error.log_if_internal();
    let status = error.status();
    let message = error.to_string();
    let cx = cx.with(Metadata::new().title(format!("{} — cocoon", status.as_u16())));
    view! {
        (status)
        <div class="error">
            <p class="code">(status.as_u16())</p>
            <p class="message">(message)</p>
            <p><a href="/">"← back to listing"</a></p>
        </div>
    }
    .boxed()
}

// ---------------------------------------------------------------------------
// Listing
// ---------------------------------------------------------------------------

#[derive(Debug, Default, Deserialize)]
pub struct WebListParams {
    pub page: Option<i64>,
    pub per_page: Option<i64>,
    pub revealed: Option<String>,
    pub scheduled: Option<String>,
    pub sort: Option<String>,
    pub order: Option<String>,
    pub from: Option<String>,
    pub to: Option<String>,
    pub q: Option<String>,
}

impl WebListParams {
    fn normalize(&self) -> std::result::Result<ListOptions, AppError> {
        let show_revealed = self.revealed.as_deref() != Some("0");
        let show_scheduled = self.scheduled.as_deref() != Some("0");
        let status = match (show_revealed, show_scheduled) {
            (true, true) => "all",
            (true, false) => "revealed",
            (false, true) => "scheduled",
            (false, false) => "none",
        };
        ListParams {
            page: self.page,
            per_page: self.per_page,
            status: Some(status.to_string()),
            sort: self.sort.clone(),
            order: self.order.clone(),
            from: self.from.clone(),
            to: self.to.clone(),
            q: self.q.clone(),
        }
        .normalize()
    }
}

#[page("/")]
pub(crate) async fn list(cx: &Cx) -> Result<BoxView<'_>> {
    let params: WebListParams = match parse_query_params(cx) {
        Ok(params) => params,
        Err(e) => return Ok(error_page(cx, &AppError::BadRequest(e.to_string()))),
    };
    let opts = match params.normalize() {
        Ok(opts) => opts,
        Err(e) => return Ok(error_page(cx, &e)),
    };
    let state = state::state(cx).clone();
    let now = now_unix();
    let (rows, has_next) = match fetch_list(&state.pool, opts.clone(), now).await {
        Ok(result) => result,
        Err(e) => return Ok(error_page(cx, &e)),
    };

    let pastes: Vec<ListRow> = rows
        .iter()
        .map(|meta| {
            let revealed = meta.publish_at <= now;
            ListRow {
                id: meta.id.clone(),
                title: if meta.title.is_empty() {
                    "—".to_string()
                } else {
                    meta.title.clone()
                },
                owner: if meta.owner == "anonymous" {
                    "anon".to_string()
                } else {
                    "telegram".to_string()
                },
                publish_at: format_rfc3339(meta.publish_at),
                created_at: format_rfc3339(meta.created_at),
                revealed,
                reveal_in: if revealed {
                    String::new()
                } else {
                    humanize(meta.publish_at - now)
                },
                subscribe_url: if revealed {
                    String::new()
                } else {
                    subscribe_url(&state, &meta.id).unwrap_or_default()
                },
            }
        })
        .collect();

    let sort = opts.sort.as_str().to_string();
    let order = opts.order.as_str().to_string();
    let query = opts.query.clone().unwrap_or_default();
    let show_revealed = opts.status.revealed;
    let show_scheduled = opts.status.scheduled;
    let page = opts.page;
    let per_page = opts.per_page;

    let build_url = |page: i64,
                     revealed: bool,
                     scheduled: bool,
                     sort: &str,
                     order: &str,
                     query: &str| {
        let mut url = format!(
            "/?page={page}&per_page={per_page}&revealed={}&scheduled={}&sort={sort}&order={order}",
            revealed as u8, scheduled as u8
        );
        if !query.is_empty() {
            url.push_str("&q=");
            url.push_str(&utf8_percent_encode(query, NON_ALPHANUMERIC).to_string());
        }
        url
    };
    let sort_target_url = |key: &str| {
        let (next_sort, next_order) = if sort == key {
            (key, if order == "asc" { "desc" } else { "asc" })
        } else {
            (key, "desc")
        };
        build_url(
            1,
            show_revealed,
            show_scheduled,
            next_sort,
            next_order,
            &query,
        )
    };
    let arrow_for = |key: &str| {
        if sort != key {
            "↕"
        } else if order == "asc" {
            "▲"
        } else {
            "▼"
        }
    };

    let toggle_revealed_url = build_url(1, !show_revealed, show_scheduled, &sort, &order, &query);
    let toggle_scheduled_url = build_url(1, show_revealed, !show_scheduled, &sort, &order, &query);
    let publish_url = sort_target_url("publish_at");
    let created_url = sort_target_url("created_at");
    let publish_arrow = arrow_for("publish_at");
    let created_arrow = arrow_for("created_at");
    let prev_url = build_url(
        page - 1,
        show_revealed,
        show_scheduled,
        &sort,
        &order,
        &query,
    );
    let next_url = build_url(
        page + 1,
        show_revealed,
        show_scheduled,
        &sort,
        &order,
        &query,
    );
    let revealed_flag = show_revealed as u8;
    let scheduled_flag = show_scheduled as u8;
    let has_query = !query.is_empty();

    Ok(view! {
        <form class="search" method="get" action="/">
            <input
                type="search"
                name="q"
                value=(&query)
                placeholder="search titles…"
                aria-label="search titles"
            >
            <input type="hidden" name="revealed" value=(revealed_flag)>
            <input type="hidden" name="scheduled" value=(scheduled_flag)>
            <input type="hidden" name="sort" value=(&sort)>
            <input type="hidden" name="order" value=(&order)>
            <input type="hidden" name="per_page" value=(per_page)>
            <button type="submit">"search"</button>
            if has_query {
                <a class="clear" href="/">"clear"</a>
            }
        </form>

        <div class="filters">
            <span class="hint">"show"</span>
            <a
                class=(if show_revealed { "toggle on" } else { "toggle" })
                href=(&toggle_revealed_url)
            >"revealed"</a>
            <a
                class=(if show_scheduled { "toggle on" } else { "toggle" })
                href=(&toggle_scheduled_url)
            >"scheduled"</a>
            <span class="spacer"></span>
            <span class="hint">"click a column to sort"</span>
        </div>

        <div class="table-wrap">
            <table>
                <thead>
                    <tr>
                        <th>"id"</th>
                        <th>"title"</th>
                        <th>"by"</th>
                        <th>
                            <a
                                class=(if sort == "publish_at" { "active" } else { "" })
                                href=(&publish_url)
                            >
                                "publish at (UTC) "<span class="arrow">(publish_arrow)</span>
                            </a>
                        </th>
                        <th>
                            <a
                                class=(if sort == "created_at" { "active" } else { "" })
                                href=(&created_url)
                            >
                                "created (UTC) "<span class="arrow">(created_arrow)</span>
                            </a>
                        </th>
                        <th>"status"</th>
                        <th></th>
                    </tr>
                </thead>
                <tbody>
                    if pastes.is_empty() {
                        <tr><td colspan="7" class="empty">"no pastes match"</td></tr>
                    } else {
                        for p in pastes {
                            <tr>
                                <td class="id"><a href=(format!("/p/{}", p.id))>(&p.id)</a></td>
                                <td class="title" title=(&p.title)>(&p.title)</td>
                                <td class="hint">(&p.owner)</td>
                                <td>(&p.publish_at)</td>
                                <td>(&p.created_at)</td>
                                if p.revealed {
                                    <td>"revealed"</td>
                                } else {
                                    <td class="scheduled">"scheduled · in " (&p.reveal_in)</td>
                                }
                                <td>
                                    if !p.subscribe_url.is_empty() {
                                        <a href=(&p.subscribe_url) title="notify me on Telegram">"🔔"</a>
                                    }
                                </td>
                            </tr>
                        }
                    }
                </tbody>
            </table>
        </div>

        <nav>
            if page > 1 {
                <a href=(&prev_url)>"← prev"</a>
            } else {
                <span></span>
            }
            <span class="spacer"></span>
            <span>"page " (page)</span>
            <span class="spacer"></span>
            if has_next {
                <a href=(&next_url)>"next →"</a>
            } else {
                <span></span>
            }
        </nav>
    }
    .boxed())
}

fn subscribe_url(state: &AppState, id: &str) -> Option<String> {
    if state.bot_username.is_empty() {
        None
    } else {
        Some(format!(
            "https://t.me/{}?start=subscribe_{id}",
            state.bot_username
        ))
    }
}

fn humanize(seconds: i64) -> String {
    if seconds <= 0 {
        return "now".to_string();
    }
    let days = seconds / 86_400;
    let hours = (seconds % 86_400) / 3_600;
    let minutes = (seconds % 3_600) / 60;
    if days > 0 {
        format!("{days}d {hours}h")
    } else if hours > 0 {
        format!("{hours}h {minutes}m")
    } else {
        format!("{minutes}m")
    }
}

struct ListRow {
    id: String,
    title: String,
    owner: String,
    publish_at: String,
    created_at: String,
    revealed: bool,
    reveal_in: String,
    subscribe_url: String,
}

// ---------------------------------------------------------------------------
// Read
// ---------------------------------------------------------------------------

#[route(GET "/p/{id}")]
pub(crate) async fn read(cx: &Cx) -> Result<Response> {
    let state = state::state(cx).clone();
    let paste_id = id(cx).to_string();
    let paste = match store::run(&state.pool, move |db| store::get_paste(db, &paste_id)).await {
        Ok(paste) => paste,
        Err(e) => return e.into_response(cx),
    };
    let Some(paste) = paste else {
        return AppError::NotFound.into_response(cx);
    };
    if !can_read(User::Anonymous, &paste.owner, paste.publish_at, now_unix()) {
        let reveal_at = format_rfc3339(paste.publish_at);
        let response = Response::builder()
            .status(StatusCode::TOO_EARLY)
            .header(header::CONTENT_TYPE, "text/plain; charset=utf-8")
            .header("x-reveal-at", reveal_at.as_str())
            .body(Body::from(format!(
                "this paste is not revealed yet; it reveals at {reveal_at}\n"
            )))?;
        return Ok(response);
    }
    let response = Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "text/plain; charset=utf-8")
        .body(Body::from(paste.content))?;
    Ok(response)
}

// ---------------------------------------------------------------------------
// Creation
// ---------------------------------------------------------------------------

#[derive(Debug, Default, Deserialize)]
pub struct NewPasteForm {
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub content: String,
    #[serde(default)]
    pub publish_at: Option<String>,
    #[serde(default)]
    pub private: bool,
}

impl NewPasteForm {
    fn publish_at_raw(&self) -> &str {
        self.publish_at.as_deref().unwrap_or("")
    }
}

fn new_page<'a>(cx: &'a Cx, error: String, form: NewPasteForm) -> BoxView<'a> {
    let _ = cx;
    let NewPasteForm {
        title,
        content,
        publish_at,
        private,
    } = form;
    let publish_at = publish_at.unwrap_or_default();
    view! {
        if !error.is_empty() {
            <p class="error-banner">(error)</p>
        }

        <form class="new" method="post" action="/new">
            <label>
                "title"
                <input
                    type="text"
                    name="title"
                    maxlength="256"
                    value=(&title)
                    placeholder="optional, shown in the listing"
                >
            </label>

            <label>
                "content"
                <textarea name="content" rows="14" placeholder="paste content…">(content)</textarea>
            </label>

            <label>
                "publish at (UTC, optional)"
                <input
                    type="datetime-local"
                    name="publish_at"
                    step="1"
                    value=(&publish_at)
                >
            </label>

            <label class="checkbox">
                <input type="checkbox" name="private" value="true" checked=(private)>
                "private (do not show in the public listing)"
            </label>

            <button type="submit">"create paste"</button>
        </form>
    }
    .boxed()
}

#[page("/new", with(Metadata::new().title("new paste — cocoon")))]
pub(crate) async fn new_form(cx: &Cx) -> Result<BoxView<'_>> {
    Ok(new_page(cx, String::new(), NewPasteForm::default()))
}

#[page(POST "/new", with(Metadata::new().title("new paste — cocoon")))]
pub(crate) async fn create(cx: &Cx, Form(form): Form<NewPasteForm>) -> Result<BoxView<'_>> {
    let raw_time = form.publish_at_raw().trim().to_string();
    let publish_at = if raw_time.is_empty() {
        now_unix()
    } else {
        match parse_publish_at(&raw_time) {
            Ok(value) => value,
            Err(message) => return Ok(new_page(cx, message, form)),
        }
    };
    let title = form.title.trim().to_string();
    let content = form.content.clone();
    let private = form.private;
    let state = state::state(cx).clone();
    let max_content_bytes = state.config.max_content_bytes;
    match store::run(&state.pool, move |conn| {
        store::create_paste(
            conn,
            User::Anonymous,
            &content,
            &title,
            publish_at,
            private,
            max_content_bytes,
        )
    })
    .await
    {
        Ok(id) => Err(see_other(format!("/created/{id}")).into()),
        // An identical anonymous paste already exists; point at it.
        Err(AppError::Duplicate(id)) => Err(see_other(format!("/created/{id}")).into()),
        Err(AppError::PayloadTooLarge { max }) => Ok(new_page(
            cx,
            format!("Content is limited to {max} bytes."),
            form,
        )),
        Err(AppError::BadRequest(message)) => Ok(new_page(cx, message, form)),
        Err(e) => Ok(error_page(cx, &e)),
    }
}

#[page("/created/{id}", with(Metadata::new().title("created — cocoon")))]
pub(crate) async fn created(cx: &Cx) -> Result<BoxView<'_>> {
    let state = state::state(cx).clone();
    let paste_id = id(cx).to_string();
    let paste = match store::run(&state.pool, move |db| store::get_paste(db, &paste_id)).await {
        Ok(Some(paste)) => paste,
        Ok(None) => return Ok(error_page(cx, &AppError::NotFound)),
        Err(e) => return Ok(error_page(cx, &e)),
    };
    let id = paste.id.clone();
    let title = paste.title.clone();
    let publish_at = format_rfc3339(paste.publish_at);
    let read_url = state.config.absolute_url(&format!("/p/{id}"));
    let subscribe_url = subscribe_url(&state, &id).unwrap_or_default();
    let revealed = paste.publish_at <= now_unix();
    let private = paste.private;
    Ok(view! {
        <div class="card">
            <div class="id">(id)</div>
            if title.is_empty() {
                <div class="meta">"no title"</div>
            } else {
                <div class="meta">(title)</div>
            }
            <div class="meta">
                if revealed {
                    "public"
                } else {
                    "reveals at " (publish_at) " UTC"
                }
                if private {
                    " · private (not listed)"
                }
            </div>

            <p>
                <a href=(&read_url)>"raw link"</a>
                if !subscribe_url.is_empty() {
                    " · "<a href=(&subscribe_url)>"notify me on Telegram"</a>
                }
            </p>

            <p class="meta">"Save this page or the id: anonymous pastes cannot be managed later."</p>
            <p><a href="/">"← back to listing"</a></p>
        </div>
    }
    .boxed())
}
