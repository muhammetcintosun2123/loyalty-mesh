// LoyaltyMesh CLI demo client — drives the deployed program end-to-end and prints
// real transaction signatures + on-chain balances. Plain ESM JS: `node demo.mjs`.
// Works against any RPC:
//   RPC_URL=http://127.0.0.1:8899 node demo.mjs        (local validator)
//   RPC_URL=https://api.devnet.solana.com node demo.mjs (devnet; payer must be funded)
//
// The mandatory "testable client that demonstrates the innovation": it registers
// two merchants, issues points, performs the CROSS-MERCHANT SWAP, then redeems.

import {
  Connection, Keypair, PublicKey, SystemProgram,
  Transaction, TransactionInstruction, sendAndConfirmTransaction, LAMPORTS_PER_SOL,
} from "@solana/web3.js";
import { readFileSync } from "node:fs";

const RPC = process.env.RPC_URL || "http://127.0.0.1:8899";
const conn = new Connection(RPC, "confirmed");

const progKp = Keypair.fromSecretKey(
  Uint8Array.from(JSON.parse(readFileSync("../target/deploy/loyalty_mesh-keypair.json", "utf8")))
);
const PROGRAM_ID = progKp.publicKey;

function name32(s) { const b = Buffer.alloc(32); b.write(s); return b; }
function u64(n) { const b = Buffer.alloc(8); b.writeBigUInt64LE(n); return b; }
// Borsh enum: [variant u8][fields...]
const initMerchant = (rate, name) => Buffer.concat([Buffer.from([0]), u64(rate), name]);
const issuePoints = (amt) => Buffer.concat([Buffer.from([1]), u64(amt)]);
const swapPoints = (amt) => Buffer.concat([Buffer.from([2]), u64(amt)]);
const redeemPoints = (amt) => Buffer.concat([Buffer.from([3]), u64(amt)]);

const merchantPda = (auth, name) =>
  PublicKey.findProgramAddressSync([Buffer.from("merchant"), auth.toBuffer(), name], PROGRAM_ID)[0];
const balancePda = (merchant, user) =>
  PublicKey.findProgramAddressSync([Buffer.from("balance"), merchant.toBuffer(), user.toBuffer()], PROGRAM_ID)[0];

async function fund(kp, sol) {
  const sig = await conn.requestAirdrop(kp.publicKey, sol * LAMPORTS_PER_SOL);
  await conn.confirmTransaction(sig, "confirmed");
}
async function send(ixs, signers, label) {
  const tx = new Transaction().add(...ixs);
  const sig = await sendAndConfirmTransaction(conn, tx, signers, { commitment: "confirmed" });
  console.log(`  ${label.padEnd(28)} tx ${sig}`);
  return sig;
}
async function readBalance(pda) {
  const acc = await conn.getAccountInfo(pda);
  if (!acc) return null;
  const d = acc.data; // is_init(1)+merchant(32)+user(32)+amount(8)+lifetime(8)+tier(1)+bump(1)
  return { amount: d.readBigUInt64LE(65), lifetime: d.readBigUInt64LE(73), tier: d[81] };
}

async function main() {
  console.log(`LoyaltyMesh demo · program ${PROGRAM_ID.toBase58()} · rpc ${RPC}\n`);
  const payer = Keypair.generate();
  const authA = Keypair.generate();
  const authB = Keypair.generate();
  const user = Keypair.generate();
  await fund(payer, 5);
  await fund(authA, 1);
  await fund(authB, 1);
  await fund(user, 1);

  const nameA = name32("CoffeeClub"), nameB = name32("BookBarn");
  const mA = merchantPda(authA.publicKey, nameA);
  const mB = merchantPda(authB.publicKey, nameB);
  const balA = balancePda(mA, user.publicKey);
  const balB = balancePda(mB, user.publicKey);

  console.log("1) register merchants (A worth 2 mesh/pt, B worth 1 mesh/pt)");
  await send([new TransactionInstruction({
    programId: PROGRAM_ID, data: initMerchant(20000n, nameA),
    keys: [
      { pubkey: payer.publicKey, isSigner: true, isWritable: true },
      { pubkey: mA, isSigner: false, isWritable: true },
      { pubkey: authA.publicKey, isSigner: true, isWritable: false },
      { pubkey: SystemProgram.programId, isSigner: false, isWritable: false },
    ],
  })], [payer, authA], "init CoffeeClub");
  await send([new TransactionInstruction({
    programId: PROGRAM_ID, data: initMerchant(10000n, nameB),
    keys: [
      { pubkey: payer.publicKey, isSigner: true, isWritable: true },
      { pubkey: mB, isSigner: false, isWritable: true },
      { pubkey: authB.publicKey, isSigner: true, isWritable: false },
      { pubkey: SystemProgram.programId, isSigner: false, isWritable: false },
    ],
  })], [payer, authB], "init BookBarn");

  const issueKeys = (m, auth, bal) => [
    { pubkey: payer.publicKey, isSigner: true, isWritable: true },
    { pubkey: m, isSigner: false, isWritable: true },
    { pubkey: auth, isSigner: true, isWritable: false },
    { pubkey: user.publicKey, isSigner: false, isWritable: false },
    { pubkey: bal, isSigner: false, isWritable: true },
    { pubkey: SystemProgram.programId, isSigner: false, isWritable: false },
  ];
  console.log("2) issue 12,000 CoffeeClub points to user (crosses silver tier) + seed BookBarn balance");
  await send([new TransactionInstruction({ programId: PROGRAM_ID, data: issuePoints(12000n), keys: issueKeys(mA, authA.publicKey, balA) })], [payer, authA], "issue 12000 @ CoffeeClub");
  await send([new TransactionInstruction({ programId: PROGRAM_ID, data: issuePoints(1n), keys: issueKeys(mB, authB.publicKey, balB) })], [payer, authB], "issue 1 @ BookBarn");

  console.log("3) CROSS-MERCHANT SWAP: 1,000 CoffeeClub -> BookBarn (2x rate x 1.05 silver = 2,100)");
  await send([new TransactionInstruction({
    programId: PROGRAM_ID, data: swapPoints(1000n),
    keys: [
      { pubkey: user.publicKey, isSigner: true, isWritable: false },
      { pubkey: mA, isSigner: false, isWritable: false },
      { pubkey: mB, isSigner: false, isWritable: false },
      { pubkey: balA, isSigner: false, isWritable: true },
      { pubkey: balB, isSigner: false, isWritable: true },
    ],
  })], [user], "swap 1000 A->B");

  console.log("4) redeem 500 BookBarn points");
  await send([new TransactionInstruction({
    programId: PROGRAM_ID, data: redeemPoints(500n),
    keys: [
      { pubkey: user.publicKey, isSigner: true, isWritable: false },
      { pubkey: mB, isSigner: false, isWritable: false },
      { pubkey: balB, isSigner: false, isWritable: true },
    ],
  })], [user], "redeem 500 @ BookBarn");

  const a = await readBalance(balA), b = await readBalance(balB);
  console.log("\nfinal on-chain state:");
  console.log(`  CoffeeClub: amount=${a?.amount} lifetime=${a?.lifetime} tier=${a?.tier}  (expect 11000 / 12000 / 1)`);
  console.log(`  BookBarn:   amount=${b?.amount} lifetime=${b?.lifetime} tier=${b?.tier}  (expect 1601 / 1 / 0)`);
  const ok = a?.amount === 11000n && b?.amount === 1601n && a?.tier === 1;
  console.log(ok ? "\nPASS — cross-merchant loyalty mesh works on-chain." : "\nMISMATCH");
  process.exit(ok ? 0 : 1);
}
main().catch((e) => { console.error(e); process.exit(1); });
