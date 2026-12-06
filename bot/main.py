import discord
from discord import app_commands
import asyncio
import aiohttp
from config import BOT_TOKEN, API_URL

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

            async with session.get(
                f"{API_URL}/api/health",
            ) as resp:
                data = await resp.json()

            if resp.status == 200:
                status = data.get("status", "unknown")
                upstream = data.get("upstream", {})
                message = f"Server: **{status}**\n"
                if upstream:
                    message += f"Upstream: **{upstream.get('status', 'unknown')}**"
                await interaction.followup.send(message, ephemeral=True)
            else:
                await interaction.followup.send(
                    f"Ping failed: {data.get('detail', 'Unknown error')}",
                    ephemeral=True
                )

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
