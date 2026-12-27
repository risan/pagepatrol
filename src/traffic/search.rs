//! Finds a page by a part of its path.

use axum::body::Body;
use axum::extract::State;
use axum::http::{Request, StatusCode};
use rusqlite::params;
use serde::Serialize;

use super::filters::Subject;
use super::text::{length, trim};
use super::time::{next_second, sql_time};
use super::{Answer, Problem};
use crate::app::{App, Shared};
use crate::http::{Query, json};

const PER_ANSWER: usize = 10;

#[derive(Debug, Serialize)]
pub struct FoundPage {
    pub slug: String,
    pub path: String,
}

#[derive(Debug, Serialize)]
pub struct FoundPages {
    pub pages: Vec<FoundPage>,
    /// Whether a larger `offset` finds more.
    pub more: bool,
}

/// Up to ten pages for `site`, `q` and `offset`, the best first.
pub async fn search_pages(app: &App, query: &Query) -> Result<FoundPages, Problem> {
    let text = trim(query.get("q").unwrap_or_default()).to_string();
    let offset = query.get("offset").unwrap_or("0");
    let is_offset = (1..=9).contains(&offset.len()) && offset.bytes().all(|byte| byte.is_ascii_digit());

    if text.is_empty() || length(&text) > 256 || !is_offset {
        return Err(Problem::wrong("Enter a page path or slug and a valid offset."));
    }

    let offset: i64 = offset.parse().unwrap_or_default();
    let subject = Subject::find(app, query)?;
    let mut terms: Vec<&str> = text.split_whitespace().collect();

    terms.sort_unstable();
    terms.dedup();

    let terms = serde_json::to_string(&terms).expect("a list of texts");
    let end = sql_time(next_second(app.now()));
    let read = move |connection: &rusqlite::Connection| {
        let (events, of_site) = subject.tables();
        // Scores distinct paths once. For abbreviated words, it takes the characters in their order, so the text is
        // never a pattern, and it never goes back in a path.
        let sql = format!(
            "WITH paths AS (
      SELECT slug, path, COUNT(*) AS views
      FROM {events}
      WHERE {of_site} AND type = 'view' AND created_at < ?4
      GROUP BY slug, path
    ), scored AS MATERIALIZED (
      SELECT slug, path, views, CASE
        WHEN slug = ?2 COLLATE NOCASE OR path = ?2 COLLATE NOCASE THEN 4
        WHEN instr(lower(paths.path), lower(?2)) OR instr(lower(slug), lower(?2)) THEN 3
        ELSE (
          SELECT MIN(CASE
            WHEN instr(lower(paths.path), lower(term.value)) OR instr(lower(slug), lower(term.value)) THEN 2
            WHEN length(term.value) BETWEEN 3 AND 32 AND term.value NOT GLOB '*[^a-zA-Z0-9]*'
              AND EXISTS (
                WITH RECURSIVE scan(rest, letters) AS (
                  VALUES (lower(paths.path), lower(term.value)), (lower(slug), lower(term.value))
                  UNION ALL
                  SELECT substr(rest, instr(rest, substr(letters, 1, 1)) + 1), substr(letters, 2)
                  FROM scan WHERE letters <> '' AND instr(rest, substr(letters, 1, 1)) > 0
                )
                SELECT 1 FROM scan WHERE letters = ''
              ) THEN 1
            ELSE 0
          END) FROM json_each(?5) AS term
        )
      END AS score FROM paths
    ), ranked AS (
      SELECT slug, path, score, SUM(views) OVER (PARTITION BY slug) AS hits,
        ROW_NUMBER() OVER (PARTITION BY slug ORDER BY score DESC, views DESC, path) AS position
      FROM scored WHERE score > 0
    )
    SELECT slug, path FROM ranked WHERE position = 1
    ORDER BY score DESC, hits DESC, slug
    LIMIT 11 OFFSET ?3"
        );
        let mut statement = connection.prepare(&sql)?;
        let found = statement.query_map(params![subject.site, text, offset, end, terms], |row| {
            Ok(FoundPage { slug: row.get(0)?, path: row.get(1)? })
        })?;

        found.collect::<rusqlite::Result<Vec<_>>>()
    };
    let mut pages = app.db.report(read).await?;
    let more = pages.len() > PER_ANSWER;

    pages.truncate(PER_ANSWER);

    Ok(FoundPages { pages, more })
}

pub async fn show(State(app): State<Shared>, request: Request<Body>) -> Answer {
    Ok(json(StatusCode::OK, &search_pages(&app, &Query::of(&request)).await?))
}
