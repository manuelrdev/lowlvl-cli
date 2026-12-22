/* SPDX-License-Identifier: Apache-2.0
 * ATmega328P registers as plain memory, so register code runs on a computer.
 * One test file defines the memory:  volatile uint8_t mock_io[MOCK_IO_SIZE];
 * Addresses are the data-space addresses of the datasheet's register summary. */
#ifndef LOWLVL_MOCK_AVR_IO_H
#define LOWLVL_MOCK_AVR_IO_H
#include <stdint.h>
#define MOCK_IO_SIZE 0x100
extern volatile uint8_t mock_io[MOCK_IO_SIZE];

#define _BV(bit) (1 << (bit))
#define _SFR(a)   (mock_io[a])
#define PINB   _SFR(0x23)
#define DDRB   _SFR(0x24)
#define PORTB  _SFR(0x25)
#define PINC   _SFR(0x26)
#define DDRC   _SFR(0x27)
#define PORTC  _SFR(0x28)
#define PIND   _SFR(0x29)
#define DDRD   _SFR(0x2A)
#define PORTD  _SFR(0x2B)
#define TCCR0A _SFR(0x44)
#define TCCR0B _SFR(0x45)
#define TCNT0  _SFR(0x46)
#define OCR0A  _SFR(0x47)
#define OCR0B  _SFR(0x48)
#define TIMSK0 _SFR(0x6E)
#define ADCSRA _SFR(0x7A)
#define ADMUX  _SFR(0x7C)
#define UCSR0A _SFR(0xC0)
#define UCSR0B _SFR(0xC1)
#define UCSR0C _SFR(0xC2)
#define UDR0   _SFR(0xC6)
enum { PB0, PB1, PB2, PB3, PB4, PB5, PB6, PB7 };
enum { PC0, PC1, PC2, PC3, PC4, PC5, PC6 };
enum { PD0, PD1, PD2, PD3, PD4, PD5, PD6, PD7 };
#endif
