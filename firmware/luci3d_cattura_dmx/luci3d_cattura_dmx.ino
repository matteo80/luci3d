// Luci3D - cattura DMX
// Arduino Uno (ATmega328P, 16 MHz) + shield DMX keyestudio / Conceptinetics (MAX485).
//
// Legge il segnale DMX in uscita dalla centralina e manda i primi 192 canali al computer
// via USB. Luci3D li salva come scena: si richiama una scena sulla centralina e si preme "Cattura".
//
// PONTICELLI DELLA SHIELD (da verificare sulla scheda):
//   - per CARICARE lo sketch: togliere il ponticello EN (shield disattivata), altrimenti
//     il ricevitore DMX occupa il pin RX e il caricamento fallisce;
//   - per USARLO: EN inserito, "Slave" (solo ricezione), TX-io, RX-uart.
//     Così il DMX entra nella seriale hardware (pin 0) e la TX (pin 1) resta libera verso il computer.
// COLLEGAMENTO: uscita DMX della centralina -> XLR d'ingresso della shield (cavo DMX 3 poli).
//
// Protocollo verso il computer, 250000 baud:
//   0xA5 0x5A  N_alto N_basso  N byte dei canali  somma(canali) & 0xFF
//   N = 0: nessun segnale DMX da più di un secondo.
//
// La seriale è gestita direttamente sui registri (niente Serial di Arduino),
// perché serve l'interruzione di ricezione per riconoscere il "break" del DMX.

#include <avr/io.h>
#include <avr/interrupt.h>

const uint16_t NCH = 192;      // canali della centralina
const uint8_t PIN_DE = 2;      // direzione del MAX485: LOW = ricezione
const uint8_t PIN_LED = 13;

volatile uint8_t rxBuf[NCH];
// Posizione nel pacchetto: 0xFFFF = in attesa di break, 0 = attesa start code, 1..NCH = canali
volatile uint16_t rxPos = 0xFFFF;
volatile bool frameReady = false;

uint8_t frame[NCH];
unsigned long lastFrameMs = 0;
unsigned long lastSendMs = 0;

ISR(USART_RX_vect) {
  uint8_t status = UCSR0A;     // va letto prima di UDR0
  uint8_t data = UDR0;
  if (status & (1 << FE0)) {   // errore di frame = break: inizia un nuovo pacchetto
    rxPos = 0;
    return;
  }
  if (rxPos == 0xFFFF || rxPos > NCH) return;
  if (rxPos == 0) {            // start code: 0 per i dati di dimmer, altrimenti si ignora il pacchetto
    rxPos = (data == 0) ? 1 : 0xFFFF;
    return;
  }
  rxBuf[rxPos - 1] = data;
  if (rxPos == NCH) frameReady = true;
  rxPos++;
}

static void txByte(uint8_t b) {
  while (!(UCSR0A & (1 << UDRE0))) {}
  UDR0 = b;
}

static void sendPacket(const uint8_t *data, uint16_t n) {
  txByte(0xA5);
  txByte(0x5A);
  txByte(n >> 8);
  txByte(n & 0xFF);
  uint8_t sum = 0;
  for (uint16_t i = 0; i < n; i++) {
    txByte(data[i]);
    sum += data[i];
  }
  txByte(sum);
}

void setup() {
  pinMode(PIN_DE, OUTPUT);
  digitalWrite(PIN_DE, LOW);   // sempre in ricezione
  pinMode(PIN_LED, OUTPUT);

  // 250000 baud, 8 bit, nessuna parità, 2 stop (formato DMX)
  UBRR0H = 0;
  UBRR0L = 3;                  // 16 MHz / (16 * 250000) - 1
  UCSR0A = 0;
  UCSR0C = (1 << USBS0) | (1 << UCSZ01) | (1 << UCSZ00);
  UCSR0B = (1 << RXEN0) | (1 << TXEN0) | (1 << RXCIE0);
  sei();
}

void loop() {
  unsigned long now = millis();
  if (frameReady) {
    // Al massimo 25 invii al secondo: bastano per l'anteprima e lasciano tempo alla ricezione
    if (now - lastSendMs >= 40) {
      cli();
      for (uint16_t i = 0; i < NCH; i++) frame[i] = rxBuf[i];
      frameReady = false;
      sei();
      sendPacket(frame, NCH);
      lastSendMs = now;
      digitalWrite(PIN_LED, !digitalRead(PIN_LED));
    }
    lastFrameMs = now;
  } else if (now - lastFrameMs > 1000 && now - lastSendMs > 500) {
    sendPacket(frame, 0);      // nessun segnale
    lastSendMs = now;
    digitalWrite(PIN_LED, LOW);
  }
}
