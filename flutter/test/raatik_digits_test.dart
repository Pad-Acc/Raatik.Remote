import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:flutter_hbb/common/formatter/id_formatter.dart';
import 'package:flutter_hbb/raatik/text/digits.dart';

void main() {
  group('normalizeDigits', () {
    test('maps Persian digits to ASCII', () {
      expect(normalizeDigits('۱۰۷۲۹۲۳۴۷'), '107292347');
    });
    test('maps Arabic-Indic digits to ASCII', () {
      expect(normalizeDigits('٠١٢٣٤٥٦٧٨٩'), '0123456789');
    });
    test('leaves letters and ASCII digits alone', () {
      expect(normalizeDigits('host-12.local:21118'), 'host-12.local:21118');
      expect(normalizeDigits(''), '');
    });
  });

  group('digitAgnosticContains', () {
    test('matches a Persian needle in a Persian haystack', () {
      expect(digitAgnosticContains('دفتر ۲', '۲'), isTrue);
    });
    test('matches a Latin needle in a Persian haystack', () {
      expect(digitAgnosticContains('دفتر ۲', '2'), isTrue);
    });
    test('matches a Persian needle in a Latin haystack', () {
      expect(digitAgnosticContains('office 2', '۲'), isTrue);
    });
    test('is case-insensitive', () {
      expect(digitAgnosticContains('Office-2', 'OFFICE'), isTrue);
    });
    test('returns false when the needle is absent', () {
      expect(digitAgnosticContains('office 2', '3'), isFalse);
    });
  });

  group('stripBidiControls', () {
    test('removes isolates, embeddings and marks', () {
      expect(stripBidiControls('\u2066107 292 347\u2069'), '107 292 347');
      expect(stripBidiControls('\u202Aabc\u202C\u200E\u200F\u061C'), 'abc');
    });
  });

  group('normalizeIdentifierInput', () {
    test('strips hyphens and spaces when the rest is a numeric ID', () {
      expect(normalizeIdentifierInput('107-292-347'), '107292347');
      expect(normalizeIdentifierInput('107 292 347\n'), '107292347');
      expect(normalizeIdentifierInput('\u2066107\u00A0292\u202F347\u2069'),
          '107292347');
    });
    test('normalises Persian digits', () {
      expect(normalizeIdentifierInput('۱۰۷ ۲۹۲ ۳۴۷'), '107292347');
    });
    test('keeps the relay suffix', () {
      expect(normalizeIdentifierInput('123 456 789/r'), '123456789/r');
      expect(normalizeIdentifierInput(r'123456789\r'), r'123456789\r');
    });
    test('strips zero-width space and BOM alongside bidi controls', () {
      expect(
          normalizeIdentifierInput(
              '\u200B107\uFEFF 292\u200B 347\uFEFF'),
          '107292347');
    });
    test('passes hostnames and ip:port through untouched', () {
      expect(normalizeIdentifierInput('192.168.1.5:21118'), '192.168.1.5:21118');
      expect(normalizeIdentifierInput('my-host.local'), 'my-host.local');
      expect(normalizeIdentifierInput('remote.raatik.ir'), 'remote.raatik.ir');
    });
  });

  group('IDTextInputFormatter', () {
    TextEditingValue apply(String oldText, String newText) =>
        IDTextInputFormatter().formatEditUpdate(
          TextEditingValue(text: oldText),
          TextEditingValue(
            text: newText,
            selection: TextSelection.collapsed(offset: newText.length),
          ),
        );

    test('groups Persian-typed digits as Latin 3-3-3', () {
      final v = apply('', '۱۰۷۲۹۲۳۴۷');
      expect(v.text, '107 292 347');
      expect(v.selection.extentOffset, 11);
    });
    test('groups a pasted hyphenated ID', () {
      expect(apply('', '107-292-347').text, '107 292 347');
    });
    test('keeps caret at the end after grouping', () {
      final v = apply('107 29', '107 292');
      expect(v.text, '107 292');
      expect(v.selection.extentOffset, 7);
    });
    test('does not touch an ip:port', () {
      expect(apply('', '192.168.1.5:21118').text, '192.168.1.5:21118');
    });
    test('clears to empty', () {
      expect(apply('107', '').text, '');
    });
  });

  group('IDTextEditingController', () {
    test('id setter normalises and groups, getter returns raw digits', () {
      final c = IDTextEditingController();
      c.id = '۱۰۷-۲۹۲-۳۴۷';
      expect(c.text, '107 292 347');
      expect(c.id, '107292347');
    });
  });

  group('identifierClipboardText', () {
    test('returns raw digits without space or isolates', () {
      expect(identifierClipboardText('\u2066231 339 258\u2069'), '231339258');
      expect(identifierClipboardText('۲۳۱ ۳۳۹ ۲۵۸'), '231339258');
    });
    test('keeps non-ID text intact apart from bidi controls', () {
      expect(identifierClipboardText('\u2066remote.raatik.ir\u2069'),
          'remote.raatik.ir');
    });
  });

  group('raatikDecimalInputFormatters', () {
    // The rule of the "Relay fallback delay in seconds" field.
    final seconds = RegExp(r'^([0-9]|[1-9][0-9])(\.[0-9]?)?$');

    Future<String> type(WidgetTester tester, String text) async {
      final controller = TextEditingController();
      addTearDown(controller.dispose);
      await tester.pumpWidget(MaterialApp(
        home: Material(
          child: TextField(
            controller: controller,
            inputFormatters: raatikDecimalInputFormatters(seconds),
          ),
        ),
      ));
      await tester.enterText(find.byType(TextField), text);
      return controller.text;
    }

    testWidgets('turns Persian digits and decimal separator into Latin ones',
        (tester) async {
      expect(await type(tester, '\u06f2'), '2');
      expect(await type(tester, '\u06f2\u066b\u06f5'), '2.5');
      expect(await type(tester, '\u06f1\u06f2.\u06f5'), '12.5');
    });
    testWidgets('turns Arabic-Indic digits into Latin ones', (tester) async {
      expect(await type(tester, '\u0663.\u0660'), '3.0');
    });
    testWidgets('keeps the rule of the field', (tester) async {
      expect(await type(tester, '2.5'), '2.5');
      expect(await type(tester, '\u06f2.\u06f5\u06f5'), isNot('2.55'));
      expect(await type(tester, 'x'), '');
    });
  });

  group('RaatikDigitsInputFormatter', () {
    TextEditingValue apply(RaatikDigitsInputFormatter f, String text) =>
        f.formatEditUpdate(
          const TextEditingValue(text: ''),
          TextEditingValue(
            text: text,
            selection: TextSelection.collapsed(offset: text.length),
          ),
        );

    test('accepts Persian digits as ASCII', () {
      expect(apply(RaatikDigitsInputFormatter(), '\u06f1\u06f2\u06f3\u06f4\u06f5\u06f6').text, '123456');
    });
    test('drops non-digits', () {
      expect(apply(RaatikDigitsInputFormatter(), '12a-3 4').text, '1234');
    });
    test('enforces maxLength', () {
      expect(apply(RaatikDigitsInputFormatter(maxLength: 4), '192000').text,
          '1920');
    });
    test('rejects values above maxValue by keeping the old value', () {
      final f = RaatikDigitsInputFormatter(maxLength: 5, maxValue: 65535);
      final v = f.formatEditUpdate(
        const TextEditingValue(text: '6553'),
        const TextEditingValue(
            text: '65536', selection: TextSelection.collapsed(offset: 5)),
      );
      expect(v.text, '6553');
      expect(apply(f, '65535').text, '65535');
    });
    test('places the caret at the end of the cleaned text', () {
      final v = apply(RaatikDigitsInputFormatter(), '\u06f1\u06f2x\u06f3');
      expect(v.text, '123');
      expect(v.selection.extentOffset, 3);
    });
  });
}
