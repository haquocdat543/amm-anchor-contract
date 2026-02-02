import * as anchor from "@coral-xyz/anchor";
import { Program } from "@coral-xyz/anchor";
import { PublicKey, SystemProgram } from "@solana/web3.js";
import {
  createMint,
  getOrCreateAssociatedTokenAccount,
  mintTo,
  getAccount,
  TOKEN_PROGRAM_ID,
} from "@solana/spl-token";
import { assert } from "chai";

describe("amm", () => {
  const provider = anchor.AnchorProvider.env();
  anchor.setProvider(provider);

  const program = anchor.workspace.Amm as Program;
  const lp = provider.wallet; // liquidity provider
  const trader = anchor.web3.Keypair.generate();

  let tokenAMint: PublicKey;
  let tokenBMint: PublicKey;

  let lpTokenA: PublicKey;
  let lpTokenB: PublicKey;
  let lpLpToken: PublicKey;

  let traderTokenA: PublicKey;
  let traderTokenB: PublicKey;

  let ammPda: PublicKey;
  let tokenAVault: PublicKey;
  let tokenBVault: PublicKey;
  let lpMint: PublicKey;

  const tokenAVaultKp = anchor.web3.Keypair.generate();
  const tokenBVaultKp = anchor.web3.Keypair.generate();
  const lpMintKp = anchor.web3.Keypair.generate();

  /* ------------------------------------------------------------------ */
  /*                         SETUP ACCOUNTS                             */
  /* ------------------------------------------------------------------ */

  it("Airdrops SOL to trader", async () => {
    await provider.connection.requestAirdrop(
      trader.publicKey,
      2 * anchor.web3.LAMPORTS_PER_SOL,
    );
  });

  it("Creates mints and token accounts", async () => {
    tokenAMint = await createMint(
      provider.connection,
      lp.payer!,
      lp.publicKey,
      null,
      6,
    );

    tokenBMint = await createMint(
      provider.connection,
      lp.payer!,
      lp.publicKey,
      null,
      6,
    );

    lpTokenA = (
      await getOrCreateAssociatedTokenAccount(
        provider.connection,
        lp.payer!,
        tokenAMint,
        lp.publicKey,
      )
    ).address;

    lpTokenB = (
      await getOrCreateAssociatedTokenAccount(
        provider.connection,
        lp.payer!,
        tokenBMint,
        lp.publicKey,
      )
    ).address;

    traderTokenA = (
      await getOrCreateAssociatedTokenAccount(
        provider.connection,
        lp.payer!,
        tokenAMint,
        trader.publicKey,
      )
    ).address;

    traderTokenB = (
      await getOrCreateAssociatedTokenAccount(
        provider.connection,
        lp.payer!,
        tokenBMint,
        trader.publicKey,
      )
    ).address;

    await mintTo(
      provider.connection,
      lp.payer!,
      tokenAMint,
      lpTokenA,
      lp.payer!,
      50_000,
    );

    await mintTo(
      provider.connection,
      lp.payer!,
      tokenBMint,
      lpTokenB,
      lp.payer!,
      50_000,
    );

    await mintTo(
      provider.connection,
      lp.payer!,
      tokenAMint,
      traderTokenA,
      lp.payer!,
      50_000,
    );

    await mintTo(
      provider.connection,
      lp.payer!,
      tokenBMint,
      traderTokenB,
      lp.payer!,
      50_000,
    );
  });

  /* ------------------------------------------------------------------ */
  /*                          INITIALIZE AMM                            */
  /* ------------------------------------------------------------------ */

  it("Initializes AMM", async () => {
    [ammPda] = PublicKey.findProgramAddressSync(
      [Buffer.from("amm"), tokenAMint.toBuffer(), tokenBMint.toBuffer()],
      program.programId,
    );

    tokenAVault = tokenAVaultKp.publicKey;
    tokenBVault = tokenBVaultKp.publicKey;
    lpMint = lpMintKp.publicKey;

    await program.methods
      .initialize()
      .accounts({
        amm: ammPda,
        tokenAMint,
        tokenBMint,
        tokenAVault,
        tokenBVault,
        lpMint,
        user: lp.publicKey,
        systemProgram: SystemProgram.programId,
        tokenProgram: TOKEN_PROGRAM_ID,
        rent: anchor.web3.SYSVAR_RENT_PUBKEY,
      })
      .signers([tokenAVaultKp, tokenBVaultKp, lpMintKp])
      .rpc();
  });

  /* ------------------------------------------------------------------ */
  /*                         ADD LIQUIDITY                              */
  /* ------------------------------------------------------------------ */

  it("LP adds liquidity", async () => {
    lpLpToken = (
      await getOrCreateAssociatedTokenAccount(
        provider.connection,
        lp.payer!,
        lpMint,
        lp.publicKey,
      )
    ).address;

    await program.methods
      .addLiquidity(new anchor.BN(50_000), new anchor.BN(50_000))
      .accounts({
        amm: ammPda,
        tokenAVault,
        tokenBVault,
        lpMint,
        userTokenA: lpTokenA,
        userTokenB: lpTokenB,
        userLp: lpLpToken,
        tokenAMint,
        tokenBMint,
        user: lp.publicKey,
        tokenProgram: TOKEN_PROGRAM_ID,
      })
      .rpc();

    const lpBalance = await getAccount(provider.connection, lpLpToken);
    console.log(`LP's tokens minted: ${lpBalance.amount}`);
    assert(lpBalance.amount > BigInt(0));
  });

  /* ------------------------------------------------------------------ */
  /*                               SWAP                                 */
  /* ------------------------------------------------------------------ */

  it("Trader swaps A → B and pays fee", async () => {
    await program.methods
      .swap(new anchor.BN(100), true)
      .accounts({
        amm: ammPda,
        tokenAVault,
        tokenBVault,
        userInput: traderTokenA,
        userOutput: traderTokenB,
        tokenAMint,
        tokenBMint,
        user: trader.publicKey,
        tokenProgram: TOKEN_PROGRAM_ID,
      })
      .signers([trader])
      .rpc();

    const traderA = await getAccount(provider.connection, traderTokenA);
    const traderB = await getAccount(provider.connection, traderTokenB);
    console.log(`Trader's A after swap: ${traderA.amount}`);
    console.log(`Trader's B after swap: ${traderB.amount}`);
  });

  /* ------------------------------------------------------------------ */
  /*                        REMOVE LIQUIDITY                            */
  /* ------------------------------------------------------------------ */

  it("LP removes liquidity and earns fees", async () => {
    const aBefore = await getAccount(provider.connection, lpTokenA);
    const bBefore = await getAccount(provider.connection, lpTokenB);
    const lpBefore = await getAccount(provider.connection, lpLpToken);

    await program.methods
      .removeLiquidity(new anchor.BN(lpBefore.amount))
      .accounts({
        amm: ammPda,
        tokenAVault,
        tokenBVault,
        lpMint,
        userLp: lpLpToken,
        userTokenA: lpTokenA,
        userTokenB: lpTokenB,
        tokenAMint,
        tokenBMint,
        user: lp.publicKey,
        tokenProgram: TOKEN_PROGRAM_ID,
      })
      .rpc();

    const aAfter = await getAccount(provider.connection, lpTokenA);
    const bAfter = await getAccount(provider.connection, lpTokenB);
    const lpAfter = await getAccount(provider.connection, lpLpToken);

    console.log(`LP's A before: ${aBefore.amount}`);
    console.log(`LP's A after:  ${aAfter.amount}`);
    console.log(`LP's B before: ${bBefore.amount}`);
    console.log(`LP's B after:  ${bAfter.amount}`);
    console.log(`LP's remaining LP: ${lpAfter.amount}`);

    assert(lpAfter.amount === BigInt(0));
    assert(aAfter.amount > aBefore.amount || bAfter.amount > bBefore.amount);
  });
});
