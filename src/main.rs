use ferrisound::{Application, Settings, telemetry};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    // A missing .env is fine; it is a convenience for local development.
    let _ = dotenvy::dotenv();

    let settings = Settings::load()?;
    telemetry::init(&settings.log);

    let app = Application::build(settings).await?;
    tracing::info!(address = %app.address(), "ferrisound listening");
    app.run().await?;
    Ok(())
}
