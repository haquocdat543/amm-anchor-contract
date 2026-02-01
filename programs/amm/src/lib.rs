use anchor_lang::prelude::*;

declare_id!("Fxb8Q1M5Q6eYDWrUMUohH19ALqGethfxb2bJwBhAC2mn");

#[program]
pub mod amm {
    use super::*;

    pub fn initialize(ctx: Context<Initialize>) -> Result<()> {
        msg!("Greetings from: {:?}", ctx.program_id);
        Ok(())
    }
}

#[derive(Accounts)]
pub struct Initialize {}
