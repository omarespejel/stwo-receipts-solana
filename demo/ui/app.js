const statusEl = document.getElementById("status");
const receiptEl = document.getElementById("receipt");
const payloadEl = document.getElementById("payload");
const healthEl = document.getElementById("health");
const summaryEl = document.getElementById("summary");

const safe = (value) => (value === undefined || value === null ? "n/a" : value);

const renderSummary = (report) => {
  if (!summaryEl) {
    return;
  }
  const receipt = report.receipt ?? {};
  const payload = report.payload ?? {};
  const compressed = report.compressed_access ?? {};
  const inputs = receipt.public_inputs ?? [];

  const items = [
    ["execution_id", safe(receipt.execution_id)],
    ["threshold", safe(inputs[0])],
    ["commitment", safe(receipt.commitment)],
    ["nullifier", safe(receipt.nullifier)],
    ["merkle_root", safe(receipt.merkle_root)],
    ["program_hash", safe(receipt.program_hash)],
    ["proof_hash", safe(receipt.proof_hash)],
    ["receipt_pda", safe(payload.receipt_pda)],
    ["nullifier_pda", safe(payload.nullifier_pda)],
    ["registry_pda", safe(payload.registry_pda)],
    ["authority", safe(payload.authority)],
    ["compressed_mint", safe(compressed.mint)],
    ["compressed_access", safe(compressed.access_pda)],
  ];

  summaryEl.innerHTML = items
    .map(
      ([label, value]) =>
        `<div class="summary-item"><span>${label}</span><strong>${value}</strong></div>`
    )
    .join("");
};

async function loadReport() {
  try {
    const response = await fetch("../report.json");
    if (!response.ok) {
      throw new Error(`Report fetch failed (${response.status})`);
    }
    const report = await response.json();
    statusEl.textContent = "Report loaded (receipt + payload + health)";
    receiptEl.textContent = JSON.stringify(report.receipt, null, 2);
    payloadEl.textContent = JSON.stringify(report.payload, null, 2);
    healthEl.textContent = JSON.stringify(report.health, null, 2);
    renderSummary(report);
  } catch (err) {
    statusEl.textContent = `Report missing: ${err.message}`;
    statusEl.style.color = "#f38ba8";
    if (summaryEl) {
      summaryEl.textContent = "Report missing.";
    }
  }
}

loadReport();
