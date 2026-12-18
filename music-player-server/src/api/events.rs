use crate::api::extract::{extract_bearer_header, extract_client_ip, extract_query_param, AuthSession};
use crate::error::AppError;
use crate::events::SseTicketStore;
use crate::state::AppState;
use axum::extract::State;
use axum::http::request::Parts;
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::Json;
use futures::stream::{self, Stream, StreamExt};
use music_protocol::{SseEvent, SseHello, SseTicketResponse};
use std::convert::Infallible;
use std::time::Duration;
use tokio_stream::wrappers::BroadcastStream;

#[utoipa::path(
    post,
    path = "/api/v1/events/ticket",
    responses((status = 200, body = SseTicketResponse))
)]
pub async fn issue_ticket(
    State(state): State<AppState>,
    AuthSession(session): AuthSession,
) -> Json<SseTicketResponse> {
    let ticket = state.sse_tickets.issue(session.id);
    Json(SseTicketResponse {
        ticket,
        expires_in: SseTicketStore::TTL_SECS,
    })
}

pub async fn sse_events(
    State(state): State<AppState>,
    parts: Parts,
) -> Result<Sse<impl Stream<Item = Result<Event, Infallible>>>, AppError> {
    let session_id = if let Some(bearer) = extract_bearer_header(&parts) {
        if bearer.starts_with(crate::security::media_ticket::MEDIA_TOKEN_PREFIX) {
            return Err(AppError::Forbidden("media token cannot open SSE".into()));
        }
        let ip = extract_client_ip(&parts);
        state
            .auth
            .authenticate_bearer(bearer, ip.as_deref())
            .await?
            .id
    } else if let Some(ticket) = extract_query_param(&parts, "ticket") {
        state
            .sse_tickets
            .consume(&ticket)
            .ok_or(AppError::Unauthorized)?
    } else {
        return Err(AppError::Unauthorized);
    };

    let (library_id, library_rev) = state.library.library_meta().await?;
    let hello = SseEvent::Hello(SseHello {
        session_id,
        library_id,
        library_rev,
        server_time: state.clock.now(),
    });
    let rx = state.hub.subscribe();

    let initial = stream::once(async move { Ok::<_, Infallible>(to_axum_event(&hello)) });
    let updates = BroadcastStream::new(rx).filter_map(move |item| async move {
        match item {
            Ok(routed) => {
                if routed.target_session.is_none() || routed.target_session == Some(session_id) {
                    Some(Ok(to_axum_event(&routed.event)))
                } else {
                    None
                }
            }
            Err(_) => None,
        }
    });

    Ok(Sse::new(initial.chain(updates))
        .keep_alive(KeepAlive::new().interval(Duration::from_secs(25)).text("ping")))
}

fn to_axum_event(ev: &SseEvent) -> Event {
    let data = serde_json::to_string(ev).unwrap_or_else(|_| "{}".to_string());
    Event::default().event(ev.event_name()).data(data)
}
