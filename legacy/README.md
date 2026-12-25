# JARVIS // Cognitive Personal Assistant with LoRAMoE

This project is a high-end personal assistant desktop application named **JARVIS**, built using Python, PyQt6, and a hybrid AI architecture combining Google's Gemini Flash model and local AGI training concepts via Low-Rank Adaptation Mixture of Experts (LoRAMoE).

---

## 🛠️ Hybrid Architecture

JARVIS divides its cognition between two distinct layers:
1. **Primary Conversational Uplink (Gemini Flash)**: 
   Operates via the Gemini API as the primary brain. It handles reasoning, language output, and complex multi-turn chats.
2. **Local AGI Subsystem (LoRAMoE)**:
   A local model (using PyTorch if available) with custom-inserted parallel LoRA adapters (experts) and a trainable router. It trains in the background to handle personal domains without forgetting its base abilities.

```
                  +---------------------------+
                  |  USER COMMAND / INQUIRY   |
                  +-------------+-------------+
                                |
                                v
               +----------------+----------------+
               |  PyQt6 Jarvis Cognitive Stream  |
               +--------+----------------+-------+
                        |                |
         (Core Uplink)  v                v  (Local Fine-Tuning)
             +----------+-------+  +-----+-------------------+
             |   Gemini Flash   |  |   LoRAMoE Local Model   |
             |   (API Brain)    |  | (Background Train/Infr) |
             +------------------+  +-----+-------------------+
                                         |
                                         | (Router assigns token
                                         |  to expert blocks)
                                         v
                         +---------------+---------------+
                         |   LoRAMoE Layer Routing       |
                         |   - E1: Conversational Expert |
                         |   - E2: System Tasks Expert   |
                         |   - E3: Knowledge Expert      |
                         +-------------------------------+
```

---

## ✨ Features

- **Animated Arc Reactor**: Custom-rendered vector widget that pulses and rotates depending on the system's active cognitive state (`idle`, `thinking`, `training`).
- **Background Training Engine**: A dedicated background QThread executing a LoRAMoE training pipeline (using PyTorch on available hardware, with automated high-fidelity fallback).
- **Diagnostics Dashboard**: Visual representation of router allocation weights to local experts, training progress indicators, system logs, and CPU/RAM load metrics.
- **Modern QSS Styling**: Deep navy glassmorphic aesthetic with custom neon cyan and blue accents.

---

## 🚀 Getting Started

### 1. Installation

Ensure you have Python 3.10+ installed. Clone or copy these project files to your directory, then install the dependencies:

```bash
pip install -r requirements.txt
```

*Note: If `torch` or `numpy` fails to install due to hardware or driver limitations, the application will run using a robust simulation layer that mimics the exact behavior of the trainer in the console logs and dashboard charts.*

### 2. Configure Gemini API Key

You can configure the Gemini Flash API connection in two ways:
- **Environment Variable**: Set `GEMINI_API_KEY` in your terminal or a `.env` file in the root directory:
  ```bash
  GEMINI_API_KEY="your-api-key-here"
  ```
- **In-App Control**: Enter your key directly into the secure **GEMINI KEY** field at the bottom-right of the dashboard interface and click **APPLY**.

### 3. Run the Application

Execute the startup script:

```bash
python app.py
```

---

## 🧠 LoRAMoE Technical Implementation

The training file [local_model_trainer.py](file:///f:/assistant/local_model_trainer.py) contains the PyTorch implementations of the core LoRAMoE blocks:

- **`LoRAMoELayer`**: Inserts a frozen linear projection layer (representing the frozen foundation model) in parallel with $N$ trainable low-rank adapters ($\text{rank} = 4$).
- **Routing Network**: Computes softmax probabilities to assign inputs dynamically to each expert.
- **Localized Balancing Constraint**: Evaluates routing outputs to ensure specific experts are assigned to specific instruction domains (e.g. Expert 1 focuses on conversational greetings, Expert 2 on local system commands, and Expert 3 on general knowledge), mitigating the issue of catastrophic forgetting.
