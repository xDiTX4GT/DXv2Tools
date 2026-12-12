import discord
from discord import app_commands
import asyncio
import aiohttp
import time
from datetime import datetime, timezone
from config import BOT_TOKEN, API_URL

STATUS_EMOJI = {
    "ok": "🟢",
    "degraded": "🟠",
    "error": "🔴",
    "unknown": "⚪",
}

STATUS_COLOR = {
    "ok": discord.Color.green(),
    "degraded": discord.Color.orange(),
    "error": discord.Color.red(),
    "unknown": discord.Color.light_grey(),
}

STATUS_LABEL = {
    "ok": "Operational",
    "degraded": "Degraded",
    "error": "Offline",
    "unknown": "Unknown",
}

CHECK_LABELS = {
    "backend": "🖥️ Backend",
    "database": "🗄️ Database",
}

CHECK_OK_LABELS = {
    "backend": "Online",
    "database": "Connected",
}

CHECK_ERROR_LABELS = {
    "backend": "Down",
    "database": "Unreachable",
}


def _status_emoji(value: str) -> str:
    return STATUS_EMOJI.get(str(value).lower(), STATUS_EMOJI["unknown"])


def _latency_emoji(latency_ms: float) -> str:
    if latency_ms < 800:
        return "🟢"
    if latency_ms < 1000:
        return "🟠"
    return "🔴"


def _check_value(key: str, value: str) -> str:
    value = str(value).lower()
    if value == "ok":
        label = CHECK_OK_LABELS.get(key, "Online")
    elif value == "error":
        label = CHECK_ERROR_LABELS.get(key, "Down")
    else:
        label = "Unknown"
    return f"{_status_emoji(value)} {label}"


def _parse_timestamp(value) -> datetime | None:
    if not isinstance(value, str):
        return None
    try:
        parsed = datetime.fromisoformat(value.replace("Z", "+00:00"))
    except ValueError:
        return None
    if parsed.tzinfo is None:
        parsed = parsed.replace(tzinfo=timezone.utc)
    return parsed


class Client(discord.Client):
    def __init__(self):
        super().__init__(intents=discord.Intents.default())
        self.tree = app_commands.CommandTree(self)

    async def setup_hook(self):
        synced = await self.tree.sync()
        print(f"Synced {len(synced)} commands")

    async def on_ready(self):
        print(f"Login as {self.user}")

    async def check_health(self, interaction: discord.Interaction, session: aiohttp.ClientSession):
        await interaction.response.defer(ephemeral=True)

        if not API_URL:
            embed = discord.Embed(
                title="🔴 DXv2Tools Status — Configuration Error",
                description="`API_URL` is not set. Please configure it in the bot environment.",
                color=STATUS_COLOR["error"],
                timestamp=datetime.now(timezone.utc),
            )
            await interaction.followup.send(embed=embed, ephemeral=True)
            return

        started = time.perf_counter()

        try:
            async with session.get(
                f"{API_URL}/rust-api/health",
                timeout=aiohttp.ClientTimeout(total=100),
            ) as resp:
                latency_ms = (time.perf_counter() - started) * 1000
                http_status = resp.status
                try:
                    data = await resp.json(content_type=None)
                except (ValueError, aiohttp.ContentTypeError):
                    data = {}
        except (aiohttp.ClientError, asyncio.TimeoutError) as exc:
            latency_ms = (time.perf_counter() - started) * 1000
            embed = discord.Embed(
                title="🔴 DXv2Tools Status — Offline",
                description=(
                    "The API did not respond. Please try again later.\n"
                    f"```{type(exc).__name__}: {exc}```"
                ),
                color=STATUS_COLOR["error"],
                timestamp=datetime.now(timezone.utc),
            )
            embed.add_field(
                name="⚡ Latency",
                value=f"🔴 `{latency_ms:.0f} ms`",
                inline=True,
            )
            embed.set_footer(text="Endpoint: /api/health")
            await interaction.followup.send(embed=embed, ephemeral=True)
            return

        if not isinstance(data, dict):
            data = {}

        status = str(data.get("status", "unknown")).lower()
        checks = data.get("checks") or {}
        backend = str(checks.get("backend", "unknown")).lower()
        database = str(checks.get("database", "unknown")).lower()

        all_ok = (
            http_status == 200
            and status == "ok"
            and backend == "ok"
            and database == "ok"
        )
        overall = "ok" if all_ok else "degraded"

        description = {
            "ok": "✅ All systems are running normally.",
            "degraded": "⚠️ The API is reachable, but some checks are failing.",
        }[overall]

        detail = data.get("detail")
        if detail and overall != "ok":
            description += f"\n> {detail}"

        embed = discord.Embed(
            title=f"{_status_emoji(overall)} DXv2Tools Status — {STATUS_LABEL[overall]}",
            description=description,
            color=STATUS_COLOR[overall],
            timestamp=_parse_timestamp(data.get("timestamp")) or datetime.now(timezone.utc),
        )

        embed.add_field(
            name=CHECK_LABELS["backend"],
            value=_check_value("backend", backend),
            inline=True,
        )
        embed.add_field(
            name=CHECK_LABELS["database"],
            value=_check_value("database", database),
            inline=True,
        )
        embed.add_field(
            name="⚡ Latency",
            value=f"{_latency_emoji(latency_ms)} `{latency_ms:.0f} ms`",
            inline=True,
        )
        embed.set_footer(text=f"HTTP {http_status} • /api/health")

        await interaction.followup.send(embed=embed, ephemeral=True)

    def register_commands(self, session: aiohttp.ClientSession):
        @self.tree.command(
            name="ping",
            description="Check Health"
        )
        async def ping(interaction: discord.Interaction):
            await self.check_health(interaction, session)


async def main():
    async with aiohttp.ClientSession() as session:
        client = Client()
        client.register_commands(session)

        try:
            await client.start(BOT_TOKEN)
        except KeyboardInterrupt:
            pass
        except Exception as e:
            import traceback
            traceback.print_exc()
            print(f"Bot stopped with error: {e}")

if __name__ == "__main__":
    asyncio.run(main())
