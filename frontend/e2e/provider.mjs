// Stands in for the assistant's provider in the browser tests. It speaks the Anthropic Messages API, reads nothing,
// and always gives the same answers.
import { createServer } from 'node:http';

const answers = {
    invoice: {
        supplier_name: 'Unknown Traders',
        invoice_no: 'S-77',
        invoiced_on: '2026-06-01',
        total: '448.00',
        lines: [
            { name: 'BRAND-READOL', pack: "10's", quantity: 10, free_quantity: 1, batch_no: 'RD-1', expiry: '08/2030', mrp: '50.00', unit_price: '40.00', gst_rate: '12' },
            { name: 'Readolx syrup', quantity: 2, unit_price: '10' },
        ],
    },
    prescription: {
        patient_name: 'Synthetic Reader',
        prescriber_name: 'Dr Synthetic',
        issued_on: '2026-12-01',
        items: [{ written: 'Brand READRX', dosage: '1-0-1 x 5 days', quantity: 10 }],
    },
    question: { report: 'payments_by_mode', from: '2026-12-01', to: '2026-12-31', all_branches: false },
};

createServer((request, response) => {
    let body = '';
    request.on('data', (part) => (body += part));
    request.on('end', () => {
        if (request.method !== 'POST') {
            return response.end('up');
        }
        const { system, messages, output_config } = JSON.parse(body);
        const content = JSON.stringify(messages);
        const job = /question/.test(content) ? 'question' : /prescription/.test(content) ? 'prescription' : 'invoice';
        // A request without a schema, or for a document without the document, would fail for real too...
        const complete = JSON.stringify(system).length > 100 && output_config?.format?.type === 'json_schema' && (job === 'question' || /"base64"/.test(content));
        response.writeHead(complete ? 200 : 400, { 'content-type': 'application/json' });
        response.end(
            JSON.stringify(
                complete
                    ? {
                          id: 'msg_test',
                          type: 'message',
                          role: 'assistant',
                          model: 'stand-in',
                          content: [{ type: 'text', text: JSON.stringify(answers[job]) }],
                          stop_reason: 'end_turn',
                          usage: { input_tokens: 1, output_tokens: 1 },
                      }
                    : { type: 'error', error: { type: 'invalid_request_error', message: 'incomplete' } },
            ),
        );
    });
}).listen(5184, '127.0.0.1');
