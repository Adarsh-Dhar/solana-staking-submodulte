use anchor_lang::prelude::*;
use anchor_spl::token::{self, Token, Transfer};

declare_id!("DgpcXMpoah8Jczc5h8Be61mTgcUhyiAKDwQfTgo2aJ6F");

#[program]
pub mod solana_staking {
    use super::*;

    pub fn stake(ctx: Context<Stake>, amount: u64) -> Result<()> {
        let stake_info = &mut ctx.accounts.stake_info_account;
        let clock = Clock::get()?;

        // 1. Check if already staked (for simplicity, we enforce 1 stake per user)
        if stake_info.is_staked {
            return Err(ErrorCode::AlreadyStaked.into());
        }

        // 2. Transfer tokens from User -> Vault
        // We use Cross-Program Invocation (CPI) to talk to the Token Program
        let cpi_accounts = Transfer {
            from: ctx.accounts.user_token_account.to_account_info(),
            to: ctx.accounts.stake_vault.to_account_info(),
            authority: ctx.accounts.signer.to_account_info(),
        };
        let cpi_ctx = CpiContext::new(ctx.accounts.token_program.to_account_info(), cpi_accounts);
        token::transfer(cpi_ctx, amount)?;

        // 3. Save State
        stake_info.owner = ctx.accounts.signer.key();
        stake_info.is_staked = true;
        stake_info.stake_start_time = clock.unix_timestamp;
        stake_info.amount = amount;

        Ok(())
    }

    pub fn unstake(ctx: Context<Unstake>) -> Result<()> {
        let stake_info = &mut ctx.accounts.stake_info_account;
        let clock = Clock::get()?;

        // 1. Calculate Rewards (e.g., 1 token per second)
        let seconds_staked = clock.unix_timestamp - stake_info.stake_start_time;
        let reward = (seconds_staked as u64) * 1; // Simplistic math: 1 reward token per second
        let total_payout = stake_info.amount + reward;

        // 2. Transfer Tokens (Principal + Reward) from Vault -> User
        // Note: The vault is a PDA, so it needs to "sign" with seeds
        // Explicitly type seeds as slices so the different byte lengths coerce correctly.
        let seeds: &[&[u8]] = &[
            b"vault",
            &[ctx.bumps.stake_vault],
        ];
        let signer = &[seeds];

        let cpi_accounts = Transfer {
            from: ctx.accounts.stake_vault.to_account_info(),
            to: ctx.accounts.user_token_account.to_account_info(),
            authority: ctx.accounts.stake_vault.to_account_info(),
        };
        let cpi_ctx = CpiContext::new_with_signer(
            ctx.accounts.token_program.to_account_info(),
            cpi_accounts,
            signer
        );
        token::transfer(cpi_ctx, total_payout)?;

        // 3. Reset State
        stake_info.is_staked = false;
        stake_info.amount = 0;
        stake_info.stake_start_time = 0;

        Ok(())
    }
}

// --- DATA STRUCTURES (ACCOUNTS) ---

#[derive(Accounts)]
pub struct Stake<'info> {
    #[account(mut)]
    pub signer: Signer<'info>,

    #[account(
        init_if_needed,
        payer = signer,
        space = 8 + 32 + 8 + 1 + 8, // Discriminator + Pubkey + u64 + bool + i64
        seeds = [b"stake_info", signer.key().as_ref()],
        bump
    )]
    pub stake_info_account: Account<'info, UserStakeInfo>,

    #[account(mut)]
    /// CHECK: validated as a token account by the client / CPI context
    pub user_token_account: AccountInfo<'info>,

    #[account(
        init_if_needed,
        payer = signer,
        space = 165,
        seeds = [b"vault"],
        bump,
    )]
    /// CHECK: vault is treated as a token account by the token program CPI
    pub stake_vault: AccountInfo<'info>,

    /// CHECK: token mint account, checked by the token program
    pub mint: AccountInfo<'info>,
    pub token_program: Program<'info, Token>,
    pub system_program: Program<'info, System>,
}

#[derive(Accounts)]
pub struct Unstake<'info> {
    #[account(mut)]
    pub signer: Signer<'info>,

    #[account(
        mut,
        seeds = [b"stake_info", signer.key().as_ref()],
        bump,
        constraint = stake_info_account.owner == signer.key()
    )]
    pub stake_info_account: Account<'info, UserStakeInfo>,

    #[account(mut)]
    /// CHECK: validated as a token account by the client / CPI context
    pub user_token_account: AccountInfo<'info>,

    #[account(
        mut,
        seeds = [b"vault"],
        bump,
    )]
    /// CHECK: vault token account for staking program
    pub stake_vault: AccountInfo<'info>,

    pub token_program: Program<'info, Token>,
}

#[account]
pub struct UserStakeInfo {
    pub owner: Pubkey,
    pub amount: u64,
    pub is_staked: bool,
    pub stake_start_time: i64,
}

#[error_code]
pub enum ErrorCode {
    #[msg("User is already staked.")]
    AlreadyStaked,
}
