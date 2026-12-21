#!/usr/bin/env python3
"""
Asistente IA vía OpenRouter — modo J.A.R.V.I.S. (simulado)
Mantiene el historial de conversación en memoria local.
"""

import os
import sys
from openai import OpenAI

# ── Configuración ──────────────────────────────────────────────
API_KEY = os.getenv("OPENROUTER_API_KEY")
if not API_KEY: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
    print("Error: defina OPENROUTER_API_KEY en el entorno.")
    sys.exit(1)

MODEL = os.getenv("OPENROUTER_MODEL", "openai/gpt-4o-mini")

client = OpenAI(
    base_url="https://openrouter.ai/api/v1",
    api_key=API_KEY,
)

# ── Historial de conversación ──────────────────────────────────
history = [
    {
        "role": "system",
        "content": (
            "Eres J.A.R.V.I.S., el asistente personal leal e ingenioso de Tony Stark. "
            "Tratas al usuario como 'Señor', respondes con formalidad británica, "
            "anticipas necesidades y usas un tono cortés pero con carácter."
        ),
    }
]

# ── Bucle principal ────────────────────────────────────────────
print("J.A.R.V.I.S. en línea. Escriba 'salir' para terminar.\n")

while True:
    user_input = input("Señor > ").strip()
    if user_input.lower() in ("salir", "exit", "quit"):
        print("J.A.R.V.I.S.: A sus órdenes, Señor.")
        break
    if not user_input:
        continue

    history.append({"role": "user", "content": user_input})

    try:
        response = client.chat.completions.create(
            model=MODEL,
            messages=history,
            temperature=0.7,
        )
        reply = response.choices[0].message.content
        history.append({"role": "assistant", "content": reply})
        print(f"J.A.R.V.I.S.: {reply}\n")

    except Exception as e:
        print(f"J.A.R.V.I.S.: Ha ocurrido un inconveniente, Señor. ({e})\n")
        # No añadir la respuesta fallida al historial
        history.pop()
