use anchor_lang::prelude::*;
use anchor_spl::token::{self, Burn, Mint, MintTo, Token, TokenAccount, Transfer};

declare_id!("Fxb8Q1M5Q6eYDWrUMUohH19ALqGethfxb2bJwBhAC2mn");

#[program]
pub mod amm {
    use super::*;

    pub fn initialize(ctx: Context<Initialize>) -> Result<()> {
        let amm = &mut ctx.accounts.amm;
        amm.token_a_mint = ctx.accounts.token_a_mint.key();
        amm.token_b_mint = ctx.accounts.token_b_mint.key();
        amm.token_a_vault = ctx.accounts.token_a_vault.key();
        amm.token_b_vault = ctx.accounts.token_b_vault.key();
        amm.lp_mint = ctx.accounts.lp_mint.key();
        amm.bump = ctx.bumps.amm;
        Ok(())
    }

    pub fn add_liquidity(ctx: Context<AddLiquidity>, amount_a: u64, amount_b: u64) -> Result<()> {
        require!(amount_a > 0 && amount_b > 0, AmmError::InvalidAmount);

        token::transfer(ctx.accounts.transfer_a(), amount_a)?;
        token::transfer(ctx.accounts.transfer_b(), amount_b)?;

        let vault_a = ctx.accounts.token_a_vault.amount;
        let vault_b = ctx.accounts.token_b_vault.amount;
        let supply = ctx.accounts.lp_mint.supply;

        let lp_to_mint = lp_to_mint(amount_a, amount_b, vault_a, vault_b, supply);
        require!(lp_to_mint > 0, AmmError::InvalidAmount);

        let token_a_key = ctx.accounts.token_a_mint.key();
        let token_b_key = ctx.accounts.token_b_mint.key();

        let seeds = &[
            b"amm",
            token_a_key.as_ref(),
            token_b_key.as_ref(),
            &[ctx.accounts.amm.bump],
        ];
        token::mint_to(ctx.accounts.mint_lp().with_signer(&[seeds]), lp_to_mint)?;

        Ok(())
    }

    pub fn swap(ctx: Context<Swap>, amount_in: u64, a_to_b: bool) -> Result<()> {
        require!(amount_in > 0, AmmError::InvalidAmount);

        let (input_vault, output_vault) = if a_to_b {
            (&ctx.accounts.token_a_vault, &ctx.accounts.token_b_vault)
        } else {
            (&ctx.accounts.token_b_vault, &ctx.accounts.token_a_vault)
        };

        let x = input_vault.amount as u128;
        let y = output_vault.amount as u128;
        let dx = amount_in as u128;

        // -----------------------------
        // 0.30% swap fee (Uniswap-style)
        // -----------------------------
        let dx_with_fee = dx * 997 / 1000;
        let dy = (dx_with_fee * y) / (x + dx_with_fee);

        require!(dy > 0, AmmError::InvalidAmount);

        // User -> pool
        token::transfer(ctx.accounts.transfer_in(input_vault), amount_in)?;

        // PDA signer
        let token_a_key = ctx.accounts.token_a_mint.key();
        let token_b_key = ctx.accounts.token_b_mint.key();

        let seeds = &[
            b"amm",
            token_a_key.as_ref(),
            token_b_key.as_ref(),
            &[ctx.accounts.amm.bump],
        ];

        // Pool -> user
        token::transfer(
            ctx.accounts
                .transfer_out(output_vault)
                .with_signer(&[seeds]),
            dy as u64,
        )?;

        Ok(())
    }

    pub fn remove_liquidity(ctx: Context<RemoveLiquidity>, lp_amount: u64) -> Result<()> {
        require!(lp_amount > 0, AmmError::InvalidAmount);

        let vault_a = ctx.accounts.token_a_vault.amount;
        let vault_b = ctx.accounts.token_b_vault.amount;
        let supply = ctx.accounts.lp_mint.supply;

        require!(supply > 0, AmmError::InvalidAmount);

        let amount_a = lp_amount * vault_a / supply;
        let amount_b = lp_amount * vault_b / supply;

        token::burn(ctx.accounts.burn_lp(), lp_amount)?;

        let token_a_key = ctx.accounts.token_a_mint.key();
        let token_b_key = ctx.accounts.token_b_mint.key();

        let seeds = &[
            b"amm",
            token_a_key.as_ref(),
            token_b_key.as_ref(),
            &[ctx.accounts.amm.bump],
        ];
        token::transfer(ctx.accounts.transfer_a().with_signer(&[seeds]), amount_a)?;
        token::transfer(ctx.accounts.transfer_b().with_signer(&[seeds]), amount_b)?;

        Ok(())
    }
}

/* -------------------------------------------------------------------------- */
/*                                   ACCOUNTS                                 */
/* -------------------------------------------------------------------------- */

#[derive(Accounts)]
pub struct Initialize<'info> {
    #[account(
        init,
        payer = user,
        space = 8 + Amm::INIT_SPACE,
        seeds = [b"amm", token_a_mint.key().as_ref(), token_b_mint.key().as_ref()],
        bump
    )]
    pub amm: Account<'info, Amm>,

    pub token_a_mint: Account<'info, Mint>,
    pub token_b_mint: Account<'info, Mint>,

    #[account(
        init,
        payer = user,
        token::mint = token_a_mint,
        token::authority = amm
    )]
    pub token_a_vault: Account<'info, TokenAccount>,

    #[account(
        init,
        payer = user,
        token::mint = token_b_mint,
        token::authority = amm
    )]
    pub token_b_vault: Account<'info, TokenAccount>,

    #[account(
        init,
        payer = user,
        mint::decimals = 9,
        mint::authority = amm
    )]
    pub lp_mint: Account<'info, Mint>,

    #[account(mut)]
    pub user: Signer<'info>,

    pub system_program: Program<'info, System>,
    pub token_program: Program<'info, Token>,
    pub rent: Sysvar<'info, Rent>,
}

#[derive(Accounts)]
pub struct AddLiquidity<'info> {
    #[account(
        mut,
        has_one = token_a_vault,
        has_one = token_b_vault,
        has_one = lp_mint,
        has_one = token_a_mint,
        has_one = token_b_mint,
    )]
    pub amm: Account<'info, Amm>,

    #[account(
        mut,
        constraint = token_a_vault.owner == amm.key()
    )]
    pub token_a_vault: Account<'info, TokenAccount>,

    #[account(
        mut,
        constraint = token_b_vault.owner == amm.key()
    )]
    pub token_b_vault: Account<'info, TokenAccount>,

    #[account(mut)]
    pub lp_mint: Account<'info, Mint>,

    #[account(mut)]
    pub user_token_a: Account<'info, TokenAccount>,
    #[account(mut)]
    pub user_token_b: Account<'info, TokenAccount>,
    #[account(mut)]
    pub user_lp: Account<'info, TokenAccount>,

    pub token_a_mint: Account<'info, Mint>,
    pub token_b_mint: Account<'info, Mint>,

    pub user: Signer<'info>,
    pub token_program: Program<'info, Token>,
}

impl<'info> AddLiquidity<'info> {
    fn transfer_a(&self) -> CpiContext<'_, '_, '_, 'info, Transfer<'info>> {
        CpiContext::new(
            self.token_program.to_account_info(),
            Transfer {
                from: self.user_token_a.to_account_info(),
                to: self.token_a_vault.to_account_info(),
                authority: self.user.to_account_info(),
            },
        )
    }

    fn transfer_b(&self) -> CpiContext<'_, '_, '_, 'info, Transfer<'info>> {
        CpiContext::new(
            self.token_program.to_account_info(),
            Transfer {
                from: self.user_token_b.to_account_info(),
                to: self.token_b_vault.to_account_info(),
                authority: self.user.to_account_info(),
            },
        )
    }

    fn mint_lp(&self) -> CpiContext<'_, '_, '_, 'info, MintTo<'info>> {
        CpiContext::new(
            self.token_program.to_account_info(),
            MintTo {
                mint: self.lp_mint.to_account_info(),
                to: self.user_lp.to_account_info(),
                authority: self.amm.to_account_info(),
            },
        )
    }
}

#[derive(Accounts)]
pub struct Swap<'info> {
    #[account(
        mut,
        has_one = token_a_vault,
        has_one = token_b_vault,
        has_one = token_a_mint,
        has_one = token_b_mint,
    )]
    pub amm: Account<'info, Amm>,

    #[account(mut)]
    pub token_a_vault: Account<'info, TokenAccount>,
    #[account(mut)]
    pub token_b_vault: Account<'info, TokenAccount>,

    #[account(mut)]
    pub user_input: Account<'info, TokenAccount>,
    #[account(mut)]
    pub user_output: Account<'info, TokenAccount>,

    pub token_a_mint: Account<'info, Mint>,
    pub token_b_mint: Account<'info, Mint>,

    pub user: Signer<'info>,
    pub token_program: Program<'info, Token>,
}

impl<'info> Swap<'info> {
    fn transfer_in(
        &self,
        vault: &Account<'info, TokenAccount>,
    ) -> CpiContext<'_, '_, '_, 'info, Transfer<'info>> {
        CpiContext::new(
            self.token_program.to_account_info(),
            Transfer {
                from: self.user_input.to_account_info(),
                to: vault.to_account_info(),
                authority: self.user.to_account_info(),
            },
        )
    }

    fn transfer_out(
        &self,
        vault: &Account<'info, TokenAccount>,
    ) -> CpiContext<'_, '_, '_, 'info, Transfer<'info>> {
        CpiContext::new(
            self.token_program.to_account_info(),
            Transfer {
                from: vault.to_account_info(),
                to: self.user_output.to_account_info(),
                authority: self.amm.to_account_info(),
            },
        )
    }
}

#[derive(Accounts)]
pub struct RemoveLiquidity<'info> {
    #[account(
        mut,
        has_one = token_a_vault,
        has_one = token_b_vault,
        has_one = lp_mint,
        has_one = token_a_mint,
        has_one = token_b_mint,
    )]
    pub amm: Account<'info, Amm>,

    #[account(mut)]
    pub token_a_vault: Account<'info, TokenAccount>,
    #[account(mut)]
    pub token_b_vault: Account<'info, TokenAccount>,

    #[account(mut)]
    pub lp_mint: Account<'info, Mint>,

    #[account(mut)]
    pub user_lp: Account<'info, TokenAccount>,
    #[account(mut)]
    pub user_token_a: Account<'info, TokenAccount>,
    #[account(mut)]
    pub user_token_b: Account<'info, TokenAccount>,

    pub token_a_mint: Account<'info, Mint>,
    pub token_b_mint: Account<'info, Mint>,

    pub user: Signer<'info>,
    pub token_program: Program<'info, Token>,
}

impl<'info> RemoveLiquidity<'info> {
    fn burn_lp(&self) -> CpiContext<'_, '_, '_, 'info, Burn<'info>> {
        CpiContext::new(
            self.token_program.to_account_info(),
            Burn {
                mint: self.lp_mint.to_account_info(),
                from: self.user_lp.to_account_info(),
                authority: self.user.to_account_info(),
            },
        )
    }

    fn transfer_a(&self) -> CpiContext<'_, '_, '_, 'info, Transfer<'info>> {
        CpiContext::new(
            self.token_program.to_account_info(),
            Transfer {
                from: self.token_a_vault.to_account_info(),
                to: self.user_token_a.to_account_info(),
                authority: self.amm.to_account_info(),
            },
        )
    }

    fn transfer_b(&self) -> CpiContext<'_, '_, '_, 'info, Transfer<'info>> {
        CpiContext::new(
            self.token_program.to_account_info(),
            Transfer {
                from: self.token_b_vault.to_account_info(),
                to: self.user_token_b.to_account_info(),
                authority: self.amm.to_account_info(),
            },
        )
    }
}

/* -------------------------------------------------------------------------- */
/*                                   STATE                                    */
/* -------------------------------------------------------------------------- */

#[account]
#[derive(InitSpace)]
pub struct Amm {
    pub token_a_mint: Pubkey,
    pub token_b_mint: Pubkey,
    pub token_a_vault: Pubkey,
    pub token_b_vault: Pubkey,
    pub lp_mint: Pubkey,
    pub bump: u8,
}

/* -------------------------------------------------------------------------- */
/*                                   ERRORS                                   */
/* -------------------------------------------------------------------------- */

#[error_code]
pub enum AmmError {
    #[msg("Invalid amount")]
    InvalidAmount,
}

/* -------------------------------------------------------------------------- */
/*                               MATH HELPERS                                 */
/* -------------------------------------------------------------------------- */

fn lp_to_mint(amount_a: u64, amount_b: u64, vault_a: u64, vault_b: u64, supply: u64) -> u64 {
    if supply == 0 {
        integer_sqrt(amount_a.saturating_mul(amount_b))
    } else {
        let from_a = amount_a * supply / vault_a;
        let from_b = amount_b * supply / vault_b;
        from_a.min(from_b)
    }
}

fn integer_sqrt(value: u64) -> u64 {
    if value == 0 {
        return 0;
    }
    let mut x = value;
    let mut y = (x + 1) / 2;
    while y < x {
        x = y;
        y = (x + value / x) / 2;
    }
    x
}
